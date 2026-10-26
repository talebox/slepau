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
 * typed line, the pending turn (her work's strip, the ledger opened on it by a
 * click, Stop) and
 * **a drop the box refuses mid-turn** (409 "Still answering", said in the
 * message's opened menu, in red), the answer with that ledger still open on it,
 * the ledger folded and unfolded by a click, the long markdown answer top and
 * bottom, a tool round,
 * **the facts a message carries** (the time inside the bubble, the answer's
 * head row — and no `⋯` row between two messages), the menu behind the hand
 * (Copy / Retry / Edit / Delete, held open across the pending→saved settle),
 * a short bubble's own menu (and the bubble keeps its width), a file riding a
 * message, and the header's two menus.
 *
 * `tavla-room` — a room with people: the drawer's rows and dot (and the acts
 * gone from every row — a chat is renamed and deleted on its own settings
 * screen), the header with no `+` beside the faces, `Settings` first in the
 * `⋯` menu (the screen over the room: on a pair **no roster at all** — the one
 * control is her checkmark, `Lyra answers` — and no name field, `renamable`),
 * the delete's confirm opened and kept, the log with several speakers and one
 * name per run, somebody else's own menu on the left (theirs: Copy, and their
 * words are not yours to drop), the box taken out of the room and put back
 * through that checkmark and `Save` (the effort row's disappearance and return —
 * in a room with people the dial lives on the settings screen, not in the
 * header: the owner's ruling, `Effort.svelte`), and a mention's turn.
 *
 * `tavla-drawer` — the drawer's own question, one switcher over two
 * partitions by who you are talking to (the owner's ruling): **People**, the
 * household's roster, one row per person always standing — a channel's last
 * line and stamp under the name, a fresh row where there is no channel yet —
 * and **Lyra**, the box's own threads, each reading its own name with her
 * fresh-thread row at the foot — plus the People tab's own floor, `New group
 * chat` (`NewGroup.svelte`), where a group is *started* by picking: two names
 * armed, its `New group chat` into a fresh draft, the first send into a chat that exists,
 * and that throwaway group's name and deletion on the settings screen the
 * header's `⋯` opens — **the box is not among the door's ticks** (the owner's
 * ruling: *Lyra shouldn't appear on the group chat creation*; her place is
 * asked on that settings screen, as the checkmark), and **the way out of the
 * picker is the door's own row**, standing at the same floor reading `Exit new
 * group chat` (the ✕ at the picker's top was a reach up the screen); the
 * strip's own placement by **touch** (the owner's ruling: at the list column's
 * top on a desk, at the phone's floor).
 *
 * `tavla-narrow` — **the phone's own walk**, and the ruling's: the app opens
 * on the **list** (the switcher at its floor, the search and the rows above
 * it, the chat standing down behind it), a tap on a row **enters the chat**,
 * the header's back mark returns to the list, search's hits, Enter's touch
 * behaviour (a newline, not a send), the composer grown to several lines, a
 * send, a file chip — and back to the list. Run it with the touch sizes
 * (`--sizes 390x844,360x800`).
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
 * `tavla-acts` — **the message's own facts, and the acts behind the hand**
 * (`docs/ui/plan.md` §The chat's own silence, the human's "lets do ii"): the
 * time inside a person's bubble and the box's dim head row on its answer; a
 * double-click on prose that leaves the platform's own selection standing
 * (nothing is `user-select: none`); the gutter `⋯` under a hover; the menu
 * the same click, a right-click and a finger's long-press open — and the
 * prose where the long-press opens nothing but the platform's own selection;
 * the selection surface from the header's `⋯` (nothing, one and three picked,
 * the count and the marks, a drag that picks nothing, Escape); and **a send
 * that failed** — the door paused mid-send (the clock in the time's slot),
 * the drain's own refusal (the red `!`), the acts the `!` opens (Send again /
 * Delete), the refusal said again where the act was, and the queue dropped
 * clean. The failed half needs the stack's door, so it is skipped on a `--base`
 * run.
 *
 * `tavla-days` — **the day, said once, and the log's sticky label** (the
 * owner's ruling, 2026-09-28): a conversation with messages on **three days**
 * (`days_seed`: two older days staged as the box's own transcript file and
 * adopted by today's real send), the label row standing above each day's first
 * message (Today / Yesterday / the system's own date) and never inside a day,
 * and **every burst's clock** standing above the message that opens it; then the
 * log scrolled back — the same words sticking to the top edge, gone five seconds
 * after the last scroll. Its corpus needs the box's data folder, so it is a
 * stack lane.
 *
 * **Every walk starts from a known state** (`fresh_chat`: the drawer's Lyra
 * tab, whose fresh-thread row stands **always**, `lib/rooms.js::box_door`, so
 * any stack and any size can begin a fresh thread with her), and
 * every wait is relative to what was on screen before the act: a kept stack
 * remembers chats across runs (the browser's own cache does too), and a
 * predicate like "there are two answers now" is a picture of the last run.
 *
 * Sizes: the flows are size-agnostic — `drawer()` opens the drawer wherever it
 * is not standing (a desk's `☰`, a phone's `←`), and they send with Enter on a
 * desk and with the Send button on a touch screen (`lib/env.js`) — except
 * `tavla-narrow`, which is the phone's walk by name: run it with the touch
 * sizes. **Which sizes are touch is `--sizes`' own question** (a phone size
 * turns touch emulation on for the page's life, so a desk run asks for
 * `--no-touch`; `shoot.mjs`'s head says why a desk size goes first).
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { quint } from "../../apps/tavla/lib/ids.js"
import { login, many_pngs, sample_png, upload } from "./seed.mjs"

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
	"tavla-audio",
	"tavla-acts",
	"tavla-days",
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
	".sidebar .conv-list",
	".sidebar .conv-item",
	".sidebar .conv-item.active",
	// **The drawer's head** (`Switcher.svelte`): `People | Lyra`, the two
	// destinations over one list (the owner's ruling), at the list column's top
	// wherever the drawer is a column and under the list on a takeover. A
	// conversation stands in exactly one of the two: `.box` is one of the box's
	// own threads (Lyra's), a `.fresh` row is a person you have no channel with
	// yet (People's — the box's own new-thread row is `.fresh.new-thread`,
	// still hers), and a group or a person's channel is a plain chat row.
	".sidebar .swap",
	".sidebar .swap .people",
	".sidebar .swap .lyra",
	".sidebar .swap [aria-pressed=\"true\"]",
	".sidebar .conv-item.box",
	".sidebar .conv-item.fresh",
	".sidebar .conv-item.new-thread",
	".sidebar .conv-empty",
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
	// The pane the settings screen stands over (`App.svelte`): with `.settings`
	// in the same list, the two boxes are how "the screen takes the pane" is a
	// number — and the chat is still mounted under it, so the header is still
	// counted while the screen stands (hidden, `index.scss`'s `.settings-front`).
	".chat-area",
	// **The header's who row is faces alone** (the owner's ruling, 2026-09-28:
	// *faces YES, usernames no on that header*): the discs stand beside the title,
	// and the names the row used to spell are not drawn at all (a hover's `title`
	// still carries them, which is no number here). The same row of faces — one
	// component (`FaceStack.svelte`) — stands at a **drawer row's** leading edge,
	// so a group's row and the header agree about who is in the room.
	".faces",
	".conv-item .faces",
	// **She is not one of the faces** (the owner's ask, 2026-09-28): a room with
	// people she is in wears her lyre *dim* in the right cluster, beside the `⋯`
	// (`Header.svelte`), and the discs are the people alone.
	".header-right .lyra-here",
	// **The header's `+` is gone** (the owner's ruling, 2026-09-28): the row it
	// hung on is faces and nothing else (`.faces` above), and `.faces .add` is
	// not a number at all any more — not even a missing one.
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
	// The facts inside a message: **the clock a burst states**, standing above
	// the message it opens (`lib/runs.js::time_marks`), **the speaker's face and
	// name beside it** where a name is owed (a room's run head — the owner's ask,
	// 2026-09-28: *the person's face/name … in the same row as the clock*), and
	// the state marks that take the clock's place — a clock while a send waits, a
	// red `!` where it failed. `in_bubble` in the numbers was the old ruling's own
	// claim; a numeral stands beside no plate any more.
	".msg .msg-slot",
	".msg .time-slot",
	".msg .time-slot .at",
	// **The answer's own facts, one row** (the owner's ask, 2026-09-28: *fold the
	// clock on the left side so it sits on the same row as the thinking and lyra's
	// icon*): the clock on the left, her work's strip after it, and the opened
	// ledger wrapped onto the line under the two.
	".msg.assistant .head",
	".msg.assistant .head .work-strip",
	".msg.assistant .head .ledger",
	".msg .state-mark",
	".msg .state-mark.bad",
	// **The day, said once** (the owner's ruling, 2026-09-28): the label row
	// standing before each day's first message, and the same words sticking to
	// the log's top while a hand scrolls back — `.day-sticky.on` is it standing,
	// absent-or-off is it retired.
	".log .day-label",
	".log .day-sticky",
	".log .day-sticky.on",
	// The acts behind the hand: the gutter `⋯` on the message's own block — a
	// right-hugging block wears it on its left, a left-hugging one on its right
	// (`index.scss`, `GutterAct.svelte`) — the menu it opens (icon and label), and
	// the refusal said where the act was.
	".msg .gutter-act",
	".msg.user.other > .band > .gutter-act",
	".msg.assistant.participant > .plate > .gutter-act",
	".msg-menu",
	".msg-menu .menu-item",
	".msg-menu .refusal",
	".refusal-mark",
	".refusal-words",
	// The selection surface: the header's count, the marks a set carries, the
	// `✕` out, and a picked message's own tint.
	".sel-bar",
	".sel-count",
	".sel-act",
	".sel-leave",
	".sel-bar .refusal",
	".msg.picked",
	// **The live mark of a turn in flight** (`Work.svelte`): the strip's own
	// class while the answer has not landed — one selector the walks wait on.
	".work-strip.live",
	".bubble.error",
	".stopped-note",
	// **The ledger**, opened (`Work.svelte`, the head row above): her thinking as
	// it came, a call's own row, and the raw call behind it.
	".ledger .thought",
	".ledger .call",
	".ledger .call summary",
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
	// **The chat's own settings screen** (`ChatSettings.svelte`, reached from
	// the header's `⋯` → `Settings` — the menu is drawn only for a chat that
	// exists): the head and its way out (`←` on a phone, `✕` on a desk), the
	// people as ticks with the box among them — and, on a **pair**, no list at
	// all: the person is keyed to the person (`lib/rooms.js::pair`), so the
	// screen's one control is a checkmark with the words that say what it does
	// (`Lyra answers`) — and the name field, drawn **only** where
	// `lib/rooms.js::renamable` says a name is read, so *absent on a pair* is a
	// number too — a refusal said where the act was, and the acts: `Save`,
	// `Delete chat`, and the confirm it opens.
	".settings",
	".settings .head",
	".settings .person",
	".settings .person.chosen",
	".settings .answers",
	".settings .answers.on",
	".settings .mark",
	".settings .field",
	".settings .field input",
	".settings .said",
	".settings .act.save",
	".settings .act.gone",
	".settings .ask",
	".settings .act.yes",
	// **The drawer's group door** (`NewGroup.svelte`): the People tab's floor
	// row — the same `margin-top: auto` slot as her new-thread row — and the
	// small picker it opens in the list's place, its ticks (the people, one
	// `New group chat` on the confirm; **not the box** — the owner's ruling — so `.new-group .lyra-mark`
	// is absent, which is a number too), and the way out at the drawer's floor —
	// the door's own row, now reading `Exit new group chat`.
	".sidebar .conv-item.new-group",
	".new-group",
	".new-group .person",
	".new-group .person.chosen",
	".new-group .lyra-mark",
	".new-group .confirm",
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
	// `MediaBand`): the stage the picture is on, the `✕` that is the way out of
	// it, and the inspector beside it. The `✕` is a quiet disc in the stage's own
	// corner (`Details.svelte`'s `.close`), never a strip: there is no lightbox
	// bar any more, so the stage is the whole top of the surface.
	".lightbox",
	".lightbox .stage",
	".lightbox .stage .close",
	".lightbox .inspector",
	// the states only a phone shows
	"main.tavla.list-front",
	// the chat's one left mark: `☰` on a desk, `←` (back to the list) on a
	// phone — its own text is the number that says which
	".chat-area header .ghost.icon",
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

/** The household's second name, for the drawer's fresh row: a member alice has
 *  never spoken to (`tavla_seed`'s `roster_extra`). */
const MILO = "milo"
const MILO_PASS = "milo-pass-1"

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
 *
 * One knob the walks' own shapes ask for:
 *
 * - `roster_extra` — invite a second member, `milo`, who never speaks: somebody
 *   in the household alice has **no thread with**. The roster is auth's, so a
 *   person with no chat cannot be staged, only lived — through auth's own
 *   invitation door. Only `tavla-drawer` pays for him.
 * - `days` (with `data_dir`, the box's own transcript folder) — stage the
 *   three-day thread the day labels and the sticky need (`days_seed` below):
 *   older days as the box's own materialized transcript, adopted into the log
 *   by today's real send. Only `tavla-days` pays for it, and only a stack this
 *   lane raised can (a `--base` run has no box to stage files in).
 * - `owner` — the member whose conversations these are (the login the run was
 *   given); the staged transcript lands under their folder.
 */
export async function tavla_seed({
	base,
	token,
	log = console.log,
	media = false,
	media_dir,
	roster_extra = false,
	days = false,
	data_dir = null,
	owner = "alice",
} = {}) {
	const room = mint()
	const dm = mint()

	// **A pair has one channel** (`docs/tavla.md` §0), and this seed lives by it:
	// alice and bob have exactly one conversation between them — the room below,
	// with the box riding in `assistant` (never in `members`) — so the drawer
	// shows one row named `bob`, and the person's row is that channel. It used to
	// seed a second one (a "one-to-one with bob") to give the person's door a
	// thread to open, and needed a tick of daylight between the two to tell them
	// apart (`one_to_one_with` picks the newer of two rows of the same pair) —
	// the workaround was the rule's absence.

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

	// 1b. The drawer's People tab wants somebody alice has **no channel with**:
	//     a name in the roster and no conversation at all. Real, through auth's
	//     own invitation door — the roster is auth's, so this cannot be staged;
	//     milo never speaks, and nothing but his fresh row is about him. The
	//     media room wants him too — its third person, so that room is not a
	//     second channel for a pair (`docs/tavla.md` §0).
	let milo = false
	if (roster_extra || media) {
		const held = await call(base, "/auth/fed", { token })
		milo = (held?.members ?? []).some((m) => m?.user === MILO)
		if (milo) {
			log(`[tavla] milo was already home`)
		} else {
			const invite = await call(base, "/auth/invites", {
				method: "POST",
				token,
				body: { user: MILO, claims: {}, max_age: 3600, kind: "enroll" },
			})
			const redeem = await fetch(`${base}/auth/invite`, {
				method: "POST",
				headers: { "content-type": "application/json" },
				body: JSON.stringify({ id: invite.id, secret: invite.secret, user: MILO, pass: MILO_PASS }),
			})
			if (!redeem.ok)
				throw new Error(`milo's invite didn't land: ${redeem.status} ${await redeem.text()}`)
			milo = true
			log(`[tavla] milo joined by invitation — a name in the roster, and no thread`)
		}
	}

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

	// 3. The box's own thread — the assistant's chat, and **a one-to-one is
	//    born through the OpenAI door**: the plain one has nothing to add a line
	//    to when the body names no room (404, the honest "No such conversation").
	//    So it is a real turn, drained to its end, and its answer lands with it.
	//    One thread of hers is the ground every walk stands on; her own
	//    fresh-thread row is where a walk starts *another* (`box_door`,
	//    `lib/rooms.js::lyra_rows`).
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

	log(
		`[tavla] seeded: room ${room} is alice's one channel with bob (3 lines), ${dm} is the box's own chat`
	)

	// No read-back: the drawer's rows and the dot are the box's *views*, and
	// the only door to a view is the socket (`/tavla/stream`) — there is no
	// `GET /tavla/conversations` to poll. The dot is the fold's own derivation
	// from facts already saved (a message after alice's watermark, by somebody
	// else), and a missing dot in the picture is a finding, not a seed that
	// lied. A beat for the box's own writes to be on disk is all this is.
	await sleep(300)
	const corpus = { bob: !!bob, milo, room, dm, lines: spoken }
	if (days) {
		// **The day is said once, and that needs more than one day**: the
		// multi-day thread is its own corpus (`days_seed` below), only the
		// `tavla-days` walk pays for it, and only a run that raised its own
		// stack can stage it — the files live in the box's data folder.
		corpus.days = await days_seed({ base, token, data_dir, owner, log })
	}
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

// ── the multi-day corpus ──────────────────────────────────────────────
// **The day is said once** (the owner's ruling, 2026-09-28), and a corpus
// whose every conversation happened today cannot show it: a label row stands
// above each day's first message, the same words stick to the log's top while
// a hand scrolls back, and a message's own line carries its clock time alone —
// none of that is visible without messages on more than one day. The plain
// door stamps every message `at` its own clock (`tree.rs::add_node`) and no
// door takes an `at`, so older days cannot be *said* through it. They are
// **staged as the box's own materialized view** instead — a transcript file
// (`conversations/<owner>/<id>.md`: the shape `manager::load_conversation`
// reads, a box state the code knows — "a box with no log answers off the file
// alone") — and then **adopted by a real send**: the today line goes through
// the plain door, and that save commits the whole transcript to the log *with
// the file's own `at` values* (`spine::commit`'s facts carry
// `Op::MessageAdded.at` = the node's stamp), so the file, the log and every
// view agree on the three days afterwards. The day a device reads is the
// box's own fold, not this file's word of honour.

/** The thread's own title, and the name the drawer's Lyra row wears. */
const DAYS_TITLE = "the porch light"

/** Two days back — the older date the labels' third form is about. */
const DAYS_OLDER = [
	["user", 18, 40, "the porch light's still out — I'll look at it in the morning"],
	[
		"assistant",
		18,
		41,
		"Noted. The spare fuses live in the drawer by the meter, in the blue tin — I'll bring it up with the first light.",
	],
	["user", 18, 44, "if the tin is empty I'm blaming the house"],
	[
		"assistant",
		18,
		45,
		"The house accepts no blame. Take the old fuse with you — the size is stamped on its end cap, and the shop keeps the ceramic kind.",
	],
	["user", 18, 47, "noted. the hall switch is loose too — same job, or a second one?"],
	[
		"assistant",
		18,
		48,
		"A second one, and a small one: the plate is two screws and a wire. Photograph it before you loosen anything, so the way back is in the record.",
	],
]

/** Yesterday: the same thread, the next morning. */
const DAYS_YESTERDAY = [
	["user", 8, 12, "morning — the tin was empty, so it's the hardware shop at nine"],
	[
		"assistant",
		8,
		13,
		"Then it's a fuse and a short walk. Take the old one with you; the stamp on the end cap is the size they ask for.",
	],
	["user", 9, 35, "got two. one for the drawer, one for the light."],
	[
		"assistant",
		9,
		36,
		"Good. Unplug the lamp before you swap it, and don't balance on that chair — the step ladder is by the door.",
	],
	["user", 9, 41, "the hall switch can wait for the weekend. did they have the ceramic ones?"],
	[
		"assistant",
		9,
		42,
		"They did — the blue box on the counter, second shelf. Keep the spare in the tin this time and it will outlive the lamp.",
	],
]

/** Today's line, and it is really said now: **the door's own, not the file's**
 *  (the send is what adopts the staged days into the log). */
const DAYS_TODAY = "the porch light's back on — it was the fuse after all"

/** A local instant `days_ago` calendar days back, at `hour:minute` — the
 *  calendar's own days, which is what `day_label` cuts at (never 24-hour
 *  blocks). */
function day_at(days_ago, hour, minute) {
	const d = new Date()
	d.setDate(d.getDate() - days_ago)
	d.setHours(hour, minute, 0, 0)
	return Math.floor(d.getTime() / 1000)
}

/**
 * Stage the multi-day thread in the box's own data folder, adopt it with a
 * real send, and answer what landed (the walk asserts against it).
 *
 * `data_dir` is the box's own transcript folder (`<home>/tavla`) — only a run
 * that raised its
 * own stack knows it (`shoot.mjs` hands `stack.dir`'s tavla folder over); a
 * `--base` run has no box of its own to stage files in, and says so.
 */
async function days_seed({ base, token, data_dir, owner, log = console.log }) {
	if (!data_dir) {
		throw new Error(
			"the multi-day seed needs the stack's own data folder — run tavla-days on a stack this lane raised, not --base"
		)
	}
	const id = mint()
	const older = DAYS_OLDER.map(([role, hour, minute, text]) => ({
		role,
		at: day_at(2, hour, minute),
		text,
	}))
	const yesterday = DAYS_YESTERDAY.map(([role, hour, minute, text]) => ({
		role,
		at: day_at(1, hour, minute),
		text,
	}))
	const staged = [...older, ...yesterday]
	const keys = staged.map(() => mint())
	// The lines are exactly what `to_markdown` writes: the padded role, the
	// timestamp, the node key, the speaker on a person's line (the box's own
	// words may stay unsigned — a box with no log has no name to sign them
	// with), and the words.
	const body = staged
		.map(
			(l, i) =>
				`${l.role.padEnd(9)} [${l.at} ${keys[i]}${l.role === "user" ? ` ${owner}` : ""}]: ${l.text}`
		)
		.join("\n")
	const md = [
		`# Conversation ${id}`,
		"",
		"from: pixels",
		"to: localhost",
		`created: ${staged[0].at}`,
		`updated: ${staged[staged.length - 1].at}`,
		`turns: ${staged.filter((l) => l.role === "user").length}`,
		"branches: 1",
		`head: ${keys[keys.length - 1]}`,
		`title: ${DAYS_TITLE}`,
		`members: ${owner}`,
		"assistant: yes",
		"seq: 0",
		"",
		"## Main",
		"",
		body,
		"",
	].join("\n")
	const dir = join(data_dir, "conversations", owner)
	mkdirSync(dir, { recursive: true })
	writeFileSync(join(dir, `${id}.md`), md)

	// **A real send adopts it** (see the section's head): this is the one line
	// of the thread the door is allowed to time, and it is a line said now.
	await call(base, `/tavla/conversations/${id}/messages`, {
		method: "POST",
		token,
		body: { text: DAYS_TODAY, client_id: mint() },
	})

	// **The box's own export is the proof the days landed**: if the save had
	// re-rendered the file from a log of the box's clock, the staged stamps
	// would be gone — and the seed would rather fail here, where the failure is
	// still the seed's, than in a label the walk then has to explain.
	const exported = await fetch(`${base}/tavla/conversations/${id}/export`, {
		headers: { cookie: `auth=${token}` },
	}).then((r) => r.text())
	for (const l of staged) {
		if (!exported.includes(`[${l.at} `)) {
			throw new Error(`the multi-day seed lost ${l.at} (${l.text.slice(0, 30)}…): ${exported.slice(0, 400)}`)
		}
	}
	log(
		`[tavla] the multi-day thread ${id} is up: ${staged.length} staged lines over two days, adopted by today's send`
	)
	return {
		id,
		title: DAYS_TITLE,
		older_at: older[0].at,
		yesterday_at: yesterday[0].at,
		lines: [...staged, { role: "user", at: null, text: DAYS_TODAY }],
		today: DAYS_TODAY,
	}
}

// ── the band's own corpus ────────────────────────────────
// **The band's corpus is real files**, because a band is about bytes a
// browser decodes: a record that arrives as a name is not a picture. ffmpeg
// is a system dependency of this repo (AGENTS.md) and the honest maker here —
// a gif has to move, a video has to have a track, a wav has to have a length
// — and the pdf is written in this file, because a one-page pdf is five
// objects and a table of offsets, and a committed binary could not be read.

/** The media room's first line — the room's own title, which the chat header
 *  shows and the walk waits for. The drawer's row for it is named by **who is
 *  in the room** now (`lib/rooms.js::row_title`), and this room and alice's
 *  seeded one-to-one are both "bob": two chats with the same person, told
 *  apart by their last line. So the walk opens this one by its own id. */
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
	// Its people: **a third, always** (milo) — alice and bob already have their
	// one channel above, and a media room that was the same two people would be
	// the second one the pair rule forbids (`docs/tavla.md` §0).
	const plan = [
		{ text: MEDIA_TITLE, members: ["alice", BOB, MILO], assistant: true, files: [] },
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

/** Click a row by the words it wears (a sidebar row, a screen's row, a button). */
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

/** Click the last match — a screen's box row (the ticks) is always the last one. */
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

/** A point inside an element an expression names, after bringing it into
 *  view. `center` (the element's own middle), `padding` (a corner of its box,
 *  past the words), or `words` (the first text carrier inside it) — what a
 *  long-press lands on is exactly the question the prose rule answers, so the
 *  walks need all three. Null where the expression names nothing. */
async function point_of(page, expression, where = "center") {
	return page.eval(`(() => {
		const el = ${expression}
		if (!el) return null
		el.scrollIntoView({ block: "center", inline: "center" })
		const r = el.getBoundingClientRect()
		const where = ${JSON.stringify(where)}
		// **A finger's long press has to land where the app says a press is not
		// prose** (docs/ui/plan.md, The chat's own silence — the human's "lets do
		// ii"): the message's own head row — a time, her mark, her numbers, and a
		// name where a room owes one — is the one part of it that never is. (No
		// backtick may quote a name in this comment: it stands inside the template
		// literal below, and one used to close the string — the rest then parsed
		// as a tagged template and threw "head is not a function" the moment a
		// walk asked a message for its press point.) That row is the box's own
		// answer (its clock and her work's strip, the owner's ask of 2026-09-28),
		// or the speaker's name, in a room. A corner is a guess: 6px above a
		// full-width answer's bottom edge is the last line of its own words, and
		// the app is then right to leave that press to the platform (which is what
		// the room's mention-answer checkpoint found).
		if (where === "padding") {
			const head = el.querySelector(".head, .who")
			const hr = head?.getBoundingClientRect()
			if (hr && hr.width > 2 && hr.height > 2)
				return { x: hr.left + 6, y: hr.top + hr.height / 2 }
			return { x: r.left + 6, y: r.bottom - 6 }
		}
		if (where === "words") {
			const w = el.querySelector(".words, .md p, .md li, p, pre") || el
			const wr = w.getBoundingClientRect()
			if (wr.width > 2 && wr.height > 2)
				return { x: wr.left + Math.min(24, wr.width / 2), y: wr.top + wr.height / 2 }
		}
		return { x: r.left + r.width / 2, y: r.top + r.height / 2 }
	})()`)
}

/** …on the last match of a selector — "the message" when a walk has only the
 *  last one in mind (a fresh chat's newest line). */
const point_last = (page, selector, where = "center") =>
	point_of(page, `[...document.querySelectorAll(${JSON.stringify(selector)})].at(-1)`, where)

/** …on the message whose own words say `text` — a **middle** one, where "the
 *  last match" is exactly the wrong message (the drop of a middle message).
 *  The *first* match wins, so a walk names a message that stands once. */
const point_msg = (page, text, where = "center") =>
	point_of(
		page,
		`[...document.querySelectorAll(".msg")].find((m) => (m.textContent || "").includes(${JSON.stringify(text)}))`,
		where
	)

/** Bring a message into view by its own words — the scroll a picture of the
 *  drop's own neighbourhood needs (a middle message is neither end). */
async function reveal_msg(page, text) {
	const hit = await page.eval(`(() => {
		const el = [...document.querySelectorAll(".msg")].find((m) =>
			(m.textContent || "").includes(${JSON.stringify(text)})
		)
		if (!el) return false
		el.scrollIntoView({ block: "center" })
		return true
	})()`)
	await page.settle(200)
	return hit
}

/** A real click on the last match of a selector — the thing a walk means
 *  when it says "the message". A synthetic `.click()` is enough for a button
 *  whose handler only cares that it fired; a message's tap is a pointer's,
 *  so it is dispatched the way a hand would. */
async function click_last_at(page, selector, where = "center") {
	const at = await point_last(page, selector, where)
	if (!at) throw new Error(`no element for ${selector}`)
	for (const [type, buttons] of [
		["mousePressed", 1],
		["mouseReleased", 0],
	])
		await page.cmd("Input.dispatchMouseEvent", {
			type,
			x: at.x,
			y: at.y,
			button: "left",
			buttons,
			clickCount: 1,
		})
	await page.settle(200)
}

/** A real double-click on the last match of a selector: the platform's own
 *  word selection. This is the fact a `user-select: none` would have taken
 *  away (the human's "nothing is `user-select: none`"), and the one the
 *  numbers carry as `tavla.selection_text`. */
async function double_click(page, selector) {
	// The point is the first *word* the element draws (a text node's own
	// rectangle): a double-click on a coordinate can as easily land between
	// two words and select the space, which is a picture of nothing.
	const at = await page.eval(`(() => {
		const els = document.querySelectorAll(${JSON.stringify(selector)})
		const el = els[els.length - 1]
		if (!el) return null
		el.scrollIntoView({ block: "center", inline: "center" })
		const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
		for (let n = walker.nextNode(); n; n = walker.nextNode()) {
			const m = /[^\\s]+/.exec(n.textContent || "")
			if (!m) continue
			const r = document.createRange()
			r.setStart(n, m.index)
			r.setEnd(n, m.index + m[0].length)
			const rr = r.getBoundingClientRect()
			if (rr.width > 1 && rr.height > 1)
				return { x: rr.left + rr.width / 2, y: rr.top + rr.height / 2 }
		}
		const r = el.getBoundingClientRect()
		return { x: r.left + 8, y: r.top + r.height / 2 }
	})()`)
	if (!at) throw new Error(`no element for ${selector}`)
	for (const clickCount of [1, 2])
		for (const [type, buttons] of [
			["mousePressed", 1],
			["mouseReleased", 0],
		])
			await page.cmd("Input.dispatchMouseEvent", {
				type,
				x: at.x,
				y: at.y,
				button: "left",
				buttons,
				clickCount,
			})
	await page.settle(250)
}

/** A real click on the nth match of a selector (0-based; negative counts
 *  from the end) — messages are the one subject a walk has to name by place. */
async function click_nth(page, selector, i, where = "center") {
	const at = await page.eval(`(() => {
		const els = [...document.querySelectorAll(${JSON.stringify(selector)})]
		const el = els.at(${i})
		if (!el) return null
		el.scrollIntoView({ block: "center", inline: "center" })
		const r = el.getBoundingClientRect()
		const where = ${JSON.stringify(where)}
		if (where === "padding") return { x: r.left + 6, y: r.bottom - 6 }
		return { x: r.left + r.width / 2, y: r.top + r.height / 2 }
	})()`)
	if (!at) throw new Error(`no ${selector} at ${i}`)
	for (const [type, buttons] of [
		["mousePressed", 1],
		["mouseReleased", 0],
	])
		await page.cmd("Input.dispatchMouseEvent", {
			type,
			x: at.x,
			y: at.y,
			button: "left",
			buttons,
			clickCount: 1,
		})
	await page.settle(200)
}

/** A desk's second road to a message's acts: the right-click itself, at a
 *  point already chosen — so a walk can mean a message a selector cannot
 *  spell (a middle one, by its words). */
async function right_click_at(page, at) {
	for (const [type, buttons] of [
		["mousePressed", 2],
		["mouseReleased", 0],
	])
		await page.cmd("Input.dispatchMouseEvent", {
			type,
			x: at.x,
			y: at.y,
			button: "right",
			buttons,
			clickCount: 1,
		})
	await page.settle(250)
}

/** A desk's second road to a message's acts: the right-click itself. */
async function right_click(page, selector, where = "center") {
	const at = await point_last(page, selector, where)
	if (!at) throw new Error(`no element for ${selector}`)
	return right_click_at(page, at)
}

/**
 * A finger's long-press.
 *
 * **Headless chromium does not synthesize the platform's `contextmenu`** from
 * a raw touch press (`Input.dispatchTouchEvent` moves the pointer and nothing
 * else — measured, not assumed), so the walk dispatches the real touch
 * *start* — the app's own `pointerdown` reads `touch`, which is exactly what
 * its prose rule asks — and then the event the platform would send, at the
 * same point. What the app does with it is all the app's own.
 */
async function long_press_at(page, at) {
	await page.cmd("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: at.x, y: at.y }] })
	await sleep(550)
	await page.eval(`(() => {
		const el = document.elementFromPoint(${at.x}, ${at.y})
		el?.dispatchEvent(
			new MouseEvent("contextmenu", {
				bubbles: true,
				cancelable: true,
				clientX: ${at.x},
				clientY: ${at.y},
			})
		)
		return !!el
	})()`)
	await sleep(120)
	// **A long press cancels the tap it interrupted**, so the gesture ends the
	// way the platform's own recognizer ends it: a `touchCancel`, and no
	// `click`. Measured (a probe under `.tmp`, and what the first run of this
	// walk caught): a plain `touchEnd` here delivered `click` — the injection's
	// own artifact, because chromium saw a 670ms *tap* and we supplied the
	// `contextmenu` ourselves — and that click is `App`'s window click, which
	// puts away the very menu the press just asked for.
	await page.cmd("Input.dispatchTouchEvent", { type: "touchCancel", touchPoints: [] })
	await page.settle(250)
}

async function long_press(page, selector, where = "padding") {
	const at = await point_last(page, selector, where)
	if (!at) throw new Error(`no element for ${selector}`)
	return long_press_at(page, at)
}

/** A message's acts at a point, the way this size can open them: a desk
 *  right-clicks the message itself, a finger long-presses where the press is
 *  *not* prose (`docs/ui/plan.md` §The chat's own silence, the human's "lets
 *  do ii"). */
async function open_acts_at(page, size, at) {
	if (size.touch) await long_press_at(page, at)
	else await right_click_at(page, at)
}

/** A message's acts, the way this size can open them: a desk right-clicks
 *  the message itself, a finger long-presses where the press is *not* prose
 *  (`docs/ui/plan.md` §The chat's own silence, the human's "lets do ii"). */
async function open_msg_menu(page, size, selector, where = "center") {
	const at = await point_last(page, selector, where === "center" && size.touch ? "padding" : where)
	if (!at) throw new Error(`no element for ${selector}`)
	await open_acts_at(page, size, at)
}

/** …and on the message whose own words say `text` — the same acts, wherever
 *  in the log that message stands (`open_msg_menu` can only mean the last
 *  match of a selector, and a middle message is not the last one). */
async function open_msg_menu_on(page, size, text, where = "center") {
	const at = await point_msg(page, text, where === "center" && size.touch ? "padding" : where)
	if (!at) throw new Error(`no message says ${JSON.stringify(text)}`)
	await open_acts_at(page, size, at)
}

/** One item of the open message menu, by the word it wears. */
async function menu_item(page, word) {
	await click_text(page, ".msg-menu .menu-item", word)
}

/**
 * **The chat's own settings screen, opened from the header's `⋯`** — the one
 * door (`Header.svelte`'s `Settings` item, first in the menu). The menu is
 * drawn only for a chat that exists (`exportable`: `$current_id` and a
 * transcript with a line), so a brand-new draft has no door until its first
 * send saves — which is why every walk that opens this screen sends first.
 * Waits for the screen to stand; the chat stays mounted under it.
 */
async function open_chat_settings(page) {
	await page.click(".menu-btn")
	await wait_for(page, `!!document.querySelector(".chat-area header .menu")`, "the ⋯ menu")
	await click_text(page, ".chat-area header .menu .menu-item", "Settings")
	await wait_for(page, `!!document.querySelector(".settings")`, "the chat's settings screen")
	await page.settle()
}

/** A drag across prose, the way a hand selects words: press at its left,
 *  move past its right, let go. What the browser is left holding is
 *  `tavla.selection_text` in the numbers — the fact `user-select: none`
 *  would have taken away. */
async function drag_select(page, selector) {
	const at = await page.eval(`(() => {
		const els = document.querySelectorAll(${JSON.stringify(selector)})
		const el = els[els.length - 1]
		if (!el) return null
		el.scrollIntoView({ block: "center" })
		const r = el.getBoundingClientRect()
		return { x1: r.left + 2, y: r.top + r.height / 2, x2: r.right - 2 }
	})()`)
	if (!at) throw new Error(`no element for ${selector}`)
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mousePressed",
		x: at.x1,
		y: at.y,
		button: "left",
		buttons: 1,
		clickCount: 1,
	})
	for (let i = 1; i <= 4; i++)
		await page.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: at.x1 + ((at.x2 - at.x1) * i) / 4,
			y: at.y,
			button: "left",
			buttons: 1,
		})
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mouseReleased",
		x: at.x2,
		y: at.y,
		button: "left",
		buttons: 0,
		clickCount: 1,
	})
	await page.settle(250)
}

/** Escape, wherever the focus is — App's `on_window_keydown` reads it. */
async function escape(page) {
	for (const type of ["keyDown", "keyUp"])
		await page.cmd("Input.dispatchKeyEvent", {
			type,
			key: "Escape",
			code: "Escape",
			windowsVirtualKeyCode: 27,
		})
	await page.settle(200)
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

/** The drawer stands only when it is open — on a desk the `☰` asks for it,
 *  on a phone the list is the other screen and the `←` comes back to it. */
async function drawer(page) {
	if (await page.eval(`!!document.querySelector(".sidebar")`)) return
	// **Let the header settle first.** The mark *moves*: the header's geometry
	// shifts at the edges (`.notch-clear`'s `margin-left` transitions over
	// 100ms whenever the inset does), so a click aimed in the same tick as the
	// swap lands where the button *was* — the corner stamp's berth, which
	// swallows it, and the drawer never opens (the room flow's `drawer-other`,
	// 390: a 30s wait for an event nobody got). A thumb takes longer than this.
	await page.settle()
	await page.click(".chat-area header .ghost.icon")
	await wait_for(page, `!!document.querySelector(".sidebar")`, "the drawer to open")
	await page.settle()
}

/** Which half of the drawer the walk is looking at: `Switcher.svelte`'s two
 *  destinations, in the desk strip at the list column's head or in the phone's
 *  bottom bar — one component, placed by touch (`index.scss`). A destination
 *  already in force is no tap. */
async function tab(page, which) {
	const on = await page.eval(`(() => {
		const el = document.querySelector(".sidebar .swap .${which}")
		if (!el) return false
		if (el.getAttribute("aria-pressed") === "true") return true
		el.click()
		return false
	})()`)
	if (on) return
	await wait_for(
		page,
		`document.querySelector(".sidebar .swap .${which}")?.getAttribute("aria-pressed") === "true"`,
		`the ${which} destination`
	)
	await page.settle()
}

/** A known start: the **Lyra tab's fresh-thread row** — the assistant's own
 *  chat, with nothing in it. That row **always stands** (`lib/rooms.js`,
 *  `box_door` — many threads are the box's own model, so the row is where
 *  another begins), whatever the stack already holds and whichever size comes
 *  first. This browser remembers the last chat it had open, and a kept stack
 *  remembers every chat it ever had — a walk that begins wherever the last one
 *  ended is not a walk. */
async function fresh_chat(page, size) {
	await drawer(page)
	await tab(page, "lyra")
	await wait_for(
		page,
		`!!document.querySelector(".sidebar .conv-item.new-thread")`,
		"the box's own fresh-thread row"
	)
	await page.click(".sidebar .conv-item.new-thread")
	await wait_for(page, `!!document.querySelector(".answer-shapes")`, "the box's own, empty chat")
	// **The tap entered the chat** on a phone (the owner's ruling: the list is
	// home, a tap enters): the list is gone with it and the chat is the screen.
	// A desk's tap leaves the column standing, which is why this asks `touch`
	// and not the window's width.
	if (size.touch)
		await wait_for(page, `!document.querySelector(".sidebar")`, "the chat to take the screen")
	await page.settle()
}

/** Click a drawer row a person would call by that name: its own `.conv-title`,
 *  exactly (`lib/rooms.js::tab_title` — People names a chat by its own name
 *  where it wears one and by who it is with where it does not, Lyra by the
 *  thread's own name, so "bob" must never land on a group "bob and milo").
 *  `n` picks among rows that wear the same name. */
async function click_row(page, name, n = 0) {
	const hit = await page.eval(`(() => {
		const rows = [...document.querySelectorAll(".sidebar .conv-item")].filter(
			(r) => (r.querySelector(".conv-title")?.textContent || "").trim() === ${JSON.stringify(name)}
		)
		const el = rows[${n}]
		if (!el) return false
		el.click()
		return true
	})()`)
	if (!hit) throw new Error(`no drawer row named ${JSON.stringify(name)} (#${n})`)
}

/** …and a drawer row by what it is, where the walk does not know its name:
 *  the box's own rows wear `.box`, and the list is newest first. `n` counts
 *  from the top, or — negative — from the bottom: `-1` is the *oldest* row
 *  wearing the selector, which is how a walk names a chat a size that came
 *  before it did not make (the seed's own thread, under later ones). */
async function click_row_at(page, selector, n = 0) {
	const hit = await page.eval(`(() => {
		const el = [...document.querySelectorAll(${JSON.stringify(selector)})].at(${n})
		if (!el) return false
		el.click()
		return true
	})()`)
	if (!hit) throw new Error(`no drawer row at ${selector} (#${n})`)
}

/** **No drawer row runs past its own box.** This is the defect class the
 *  lane's clip count exists to catch: a class two components write, styled in
 *  one component's own `<style>`, is scoped to that component's markup — a
 *  `.conv-text` left in `Sidebar.svelte` served neither the chats' rows
 *  (`ConvRow.svelte`) nor the search's hits, and its rows laid the name and
 *  the last line out side by side, past the drawer's edge. The picture showed
 *  a cut line; only a number can say *by how much*, so the walk asserts it. */
async function rows_fit(page) {
	await wait_for(
		page,
		`[...document.querySelectorAll(".sidebar .conv-item")].every(
			(r) => r.scrollWidth <= r.clientWidth + 1
		)`,
		"every drawer row inside its own box"
	)
}

/** **The opened ledger stays inside the pane that holds it** (the owner's
 *  report, 2026-10-09: *in a chat on a narrow screen, expanding the reasoning
 *  makes the reasoning block overflow to the right instead of wrapping inside
 *  the pane*). The numbers are the harness's own — `shoot` hands back what it
 *  just wrote — and the pane is the `.chat-area` the ledger stands in: her
 *  ledger and the `<pre>` of her thinking must each end inside it.
 *
 *  `owed` is the honesty switch: at a checkpoint that *waited for* the ledger
 *  (`thinking`, the `!!document.querySelector(".ledger .thought")` above), a
 *  missing box is the finding. At a fold's two taps the ledger's absence is
 *  just the closed state — there is no box to overshoot — so it is said, not
 *  failed. What is never a pass is a box that is *there* and past the pane.
 *
 *  **The fact is the narrow screen's** (the owner's report is a phone's): a
 *  desk's column is capped and centred with room to spare, and its ledger
 *  keeps to the column, so the walk asks this at `size.phone` alone. */
function ledger_fits(size, m, where, bad, owed) {
	if (!size.phone) return
	const pane = m?.named[".chat-area"]
	if (!pane) {
		bad.push(`${where} (${size.name}): no .chat-area was measured — the ledger's pane is not there`)
		return
	}
	for (const [what, sel] of [
		["the ledger", ".msg.assistant .head .ledger"],
		["her thinking inside it", ".ledger .thought"],
	]) {
		const box = m.named[sel]
		if (!box) {
			if (owed) bad.push(`${where} (${size.name}): the opened ledger's ${what} is not on the page`)
			continue
		}
		if (box.right > pane.right + 0.5)
			bad.push(
				`${where} (${size.name}): ${what} runs past the pane — ` +
					`right ${box.right} vs .chat-area right ${pane.right}`
			)
	}
}

// ── the album a tap opens ───────────────────────────────────────────────

/**
 * **A tap on a message's pictures opens the message's *whole* album** — every
 * picture it sent, not the four tiles the collage had room to draw (the
 * owner's report, 2026-10-09: *I should be able to scroll through all of them,
 * even if they're hidden behind a +6*). `MediaBand.svelte` draws at most
 * `COLLAGE_MAX` tiles and hides the rest behind a `+N`; the fix is
 * `lib/open_pictures.js::album_of` reading the band's own declaration
 * (`data-album`) and expanding it in place, so the `+N` is where the walk goes
 * next, not where it ends.
 *
 * The facts are the harness's own (`shoot` hands back what it just wrote), so
 * the finding is *measured*, never re-probed: the `+N` badge's own text on the
 * band, the steps the walk took and the record name the lightbox's name field
 * stopped on (its own reading, never an index), the last arrow's own end, and
 * the name the badge opened. A checkpoint that sent ten pictures and drew no `+N` is
 * the finding; so is a walk that stops at the fourth.
 *
 * Phone-only, the size the report is about and the one the collage's tiles are
 * tightest on (the ledger's own gate, `ledger_fits`): the desk proves the same
 * thing and asks nothing new.
 */
function album_walks_all(size, where, bad, { ten, badge, reached, last, hidden }) {
	if (!size.phone) return
	const want = ten.length - 1
	if (!badge) bad.push(`${where} (${size.name}): the ten-picture band drew no +N badge`)
	else if (badge.more !== `+${ten.length - 4}`)
		bad.push(
			`${where} (${size.name}): the +N badge reads “${badge.more}”, not “+${ten.length - 4}” ` +
				`(${ten.length} pictures, four drawn)`
		)
	if (reached !== want)
		bad.push(
			`${where} (${size.name}): the walk took ${reached} step(s), not ${want} — the album a tap ` +
				`opened ends on “${last?.name ?? "(nothing)"}”`
		)
	if (last?.name !== ten[want])
		bad.push(
			`${where} (${size.name}): the walk stopped at “${last?.name ?? "(nothing)"}”, not the ` +
				`tenth picture (${ten[want]})`
		)
	else if (last.next_disabled !== true)
		bad.push(`${where} (${size.name}): the walk still offers → at the tenth picture`)
	if (reached === want) {
		if (!hidden) bad.push(`${where} (${size.name}): the +N badge opened nothing`)
		else if (hidden.name !== ten[4])
			bad.push(
				`${where} (${size.name}): the +N opened “${hidden.name}”, not the first hidden ` +
					`picture (${ten[4]})`
			)
	}
}

// ── the drop of a middle message ────────────────────────────────────────
//
// **The human's live bug**, quoted where it happened: "Delete still doesn't
// work, deleting a message doesn't do anything, it just re-sends every message
// after it like if it was a new message…"
//
// The act is one PATCH: `delete_message` (`store.js`) sends
// `{drop: <node key>}` to `/tavla/conversations/<id>` and applies the view that
// comes back (`on_view`); the box's door drops the span — a person's message
// with its answer — and saves, and every device renders the view it is handed.
// This section walks that act on a **saved, middle** message (one with saved
// messages after it) and writes down what really happened, from the wire down:
//
//   before   the transcript's node keys as the page's own socket received them
//            (`Network.webSocketFrameReceived`), the bubbles' own words, a
//            `.msg` stamp on every message element (the DOM's identity — what
//            "re-mounted" means, and no text can show it), and a picture
//   the act  the message's acts (a right-click on a desk, a long-press on a
//            phone — `open_msg_menu_on`, because a middle message is not the
//            last match of a selector), then `Delete`
//   after    the same three again, plus the whole request log of the window
//            from just before the click to after the view settled
//
// Then — and only then — the things a delete owes are asserted (the dropped
// message gone from the DOM, the survivors keeping their node keys, the order
// intact, the box's doors quiet, no element rebuilt). The evidence is printed
// and handed to the run's `measurements` *before* they fire, so a red run is
// still a report of what the box did, and the failure names which half broke.

/** The messages' own words, in order: every `.msg` bubble's text with the
 *  time's slot left out (the words, not the stamp beside them — a replayed
 *  node may wear a new time, and that is not the question here). */
const BUBBLES = `(() => {
	const own = (b) => {
		const w = b.querySelector(".words") ?? b
		return (w.textContent || "").replace(/\\s+/g, " ").trim()
	}
	return [...document.querySelectorAll(".msg .bubble")].map(own)
})()`

/** Stamp every message element with the DOM's own identity. A keyed
 *  `{#each}` (App.svelte: `(msg.node ?? msg.client_id ?? "ghost")`) destroys
 *  the element when the key changes, and a destroyed element takes its stamp
 *  with it — so a later read of the stamps still standing *is* the answer to
 *  "was the tail re-mounted". */
const MARK = `(() => {
	const msgs = [...document.querySelectorAll(".msg")]
	return msgs.map((m, i) => {
		m.setAttribute("data-pixels-mark", "m" + i)
		const w = m.querySelector(".bubble .words") ?? m.querySelector(".bubble") ?? m
		return {
			mark: "m" + i,
			words: (w.textContent || "").replace(/\\s+/g, " ").trim().slice(0, 60),
		}
	})
})()`

/** The stamps still standing, in document order — the elements the box did
 *  not re-key, by their own names. */
const MARKS = `[...document.querySelectorAll(".msg[data-pixels-mark]")].map((m) =>
	m.getAttribute("data-pixels-mark")
)`

/** The transcript's node keys, in the view's own order — the box's naming of
 *  the messages, read off the socket the page itself listens to. */
const keys_of = (view) => (view?.messages ?? []).map((m) => m.node ?? null)

/** Is `after` exactly `before` with one contiguous span taken out, that span
 *  starting where `start` stands? The invariant a drop must keep: everything
 *  before it untouched, everything after it keeping its own name and place.
 *  Null where no such span explains the difference (a re-keyed tail, a
 *  resurrection, a re-order — each fails it for its own reason). */
function removed_span(before, after, start) {
	const missing = before.length - after.length
	if (missing < 1 || start < 0 || start + missing > before.length) return null
	const kept = [...before.slice(0, start), ...before.slice(start + missing)]
	const same = kept.length === after.length && kept.every((v, n) => v === after[n])
	return same ? { at: start, missing, span: before.slice(start, start + missing) } : null
}

/** Poll a **lane-side** condition (a request log, a socket frame) until it
 *  holds; null when the window runs out. A wait whose failure is a fact the
 *  checkpoint writes down, never a throw that would eat the evidence. */
async function until(fn, timeout = 10000) {
	const deadline = Date.now() + timeout
	for (;;) {
		const v = await fn()
		if (v) return v
		if (Date.now() > deadline) return null
		await sleep(100)
	}
}

/** `{"drop": "…"}` out of a body, or null where the body is not that. */
function drop_key_of(post) {
	try {
		return JSON.parse(post ?? "{}")?.drop ?? null
	} catch {
		return null
	}
}

/** A text short enough for a console line — the full one still lands in the
 *  run's `measurements.json` (a markdown answer is not a terminal's business). */
const clip = (s, n = 60) => {
	const t = String(s ?? "").replace(/\s+/g, " ").trim()
	return t.length > n ? `${t.slice(0, n)}…` : t
}
const clipped = (texts) => `[${texts.map((t) => JSON.stringify(clip(t, 48))).join(", ")}]`

/**
 * Drop a saved, middle message through the UI and write the act down.
 *
 * `text` names the message by its own words (the walk's tool question);
 * `evidence` is shoot.mjs's own recorder, so the keys, the bubbles, the
 * stamps and the request log land in the run's `measurements.json` — which is
 * written even when this throws. The assertions are the last thing here: a
 * pre-fix run has already taken its pictures and said its numbers by then.
 */
async function drop_middle(page, size, shoot, { text, evidence }) {
	const resource = page.ws_subscribed("conversations/")
	if (!resource) throw new Error("the page's own socket never asked for a conversation")
	const id = resource.slice("conversations/".length)

	// ── before: the tail as the box last named it, and the DOM as it stands ──
	const before_view = page.ws_view(resource)
	const before_keys = keys_of(before_view)
	const before_texts = await page.eval(BUBBLES)
	if (!before_texts.includes(text))
		throw new Error(`no bubble says ${JSON.stringify(text)} — the walk's middle message is gone`)
	await reveal_msg(page, text)
	const before_marks = await page.eval(MARK)
	await shoot("drop-middle-before", size)

	// ── the act: the message's own menu, Delete, and the PATCH it sends ──
	const t0 = Date.now()
	await open_msg_menu_on(page, size, text)
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "the middle message's acts")
	await page.settle(150)
	await menu_item(page, "Delete")
	const patch = await until(
		() =>
			page.requests.find(
				(r) =>
					r.method === "PATCH" &&
					r.url.includes(`/tavla/conversations/${id}`) &&
					r.at >= t0
			),
		15000
	)

	// ── after: the view the page's socket was handed, and the DOM it drew ──
	// One ping per save, one ping one ask (`store.js`'s `TavlaDB`): the box's
	// own write is what makes the page ask again, so the *after* view arrives on
	// the page's own socket, not from the checkpoint's wishful thinking.
	const after_view = await until(() => page.ws_view(resource, { after: patch?.at ?? t0 }))
	await page.settle(600)
	const after_texts = await page.eval(BUBBLES)
	const after_marks = await page.eval(MARKS)
	const log = await page.request_log({ from: t0 })
	const patched = log.find((r) => r.method === "PATCH" && r.url.includes(`/tavla/conversations/${id}`))
	const drop_key = drop_key_of(patched?.post)
	const after_keys = keys_of(after_view)

	// A picture of the drop's own neighbourhood: the message that followed the
	// dropped one is the place to look, and it stands in both worlds.
	const after_text = before_texts[before_texts.indexOf(text) + 2]
	if (after_text) await reveal_msg(page, after_text)
	await shoot("drop-middle-after", size)

	// ── the evidence, said before anything is asserted ──
	// **A message the drop did not take must still be the element it was.** The
	// `{#each}` is keyed by the node (`App.svelte`) and renders one `.msg` per
	// view message in the same order, so a before-view key and its element stand
	// at the same index — and the elements the drop *does* take are supposed to
	// go, which is not a rebuild. Where the two lists do not line up (an element
	// the view does not explain), fall back to words: a stamp that is gone while
	// its words still stand is a message that was rebuilt.
	const keyed = before_marks.length === before_keys.length
	const remounted = keyed
		? before_keys.flatMap((key, i) =>
				after_keys.includes(key) && !after_marks.includes(before_marks[i].mark)
					? [{ ...before_marks[i], key }]
					: []
			)
		: before_marks.filter((m) => !after_marks.includes(m.mark) && after_texts.includes(m.words))
	const duplicates = after_texts.filter((t, i) => after_texts.indexOf(t) !== i)
	// The box's own answer as a shape, for a reader who is fixing the box: the
	// sequence, the head it claims, and one line per message (role, key, words).
	const view_summary = (view) =>
		view && {
			seq: view.seq ?? null,
			head: view.head ?? null,
			count: (view.messages ?? []).length,
			messages: (view.messages ?? []).map((m) => ({
				role: m.role,
				node: m.node ?? null,
				content: clip(m.content, 40),
			})),
		}
	const window_ = {
		flow: "tavla-chat",
		size: size.name,
		resource,
		message: text,
		patch: patched ?? null,
		keys: { before: before_keys, after: after_keys, drop: drop_key },
		views: { before: view_summary(before_view), after: view_summary(after_view) },
		bubbles: { before: before_texts, after: after_texts, duplicated: duplicates },
		stamps: {
			before: before_marks.map((m) => m.mark),
			after: after_marks,
			keyed,
			remounted: remounted.map((m) => ({ mark: m.mark, words: m.words, key: m.key ?? null })),
		},
		requests: log,
	}
	console.log(
		`\n[pixels] drop-middle — tavla-chat, ${size.name}: the middle message ` +
			`${JSON.stringify(text)} (${resource})`
	)
	console.log(
		`[pixels]   PATCH ${patched?.status ?? "(none seen)"} ${patched?.url ?? ""}` +
			`\n[pixels]     sent: ${patched?.post ?? "—"}` +
			`\n[pixels]     got:  ${patched?.body ? patched.body.slice(0, 240) : "—"}`
	)
	console.log(`[pixels]   keys before [${before_keys.join(", ")}]`)
	console.log(`[pixels]   keys after  [${after_keys.join(", ")}]`)
	console.log(`[pixels]   drop key    ${drop_key ?? "—"}`)
	console.log(
		`[pixels]   view: seq ${before_view?.seq ?? "—"} head ${before_view?.head ?? "—"} ` +
			`(${before_keys.length} messages) → seq ${after_view?.seq ?? "—"} head ` +
			`${after_view?.head ?? "—"} (${after_keys.length} messages)`
	)
	console.log(`[pixels]   bubbles before ${clipped(before_texts)}`)
	console.log(`[pixels]   bubbles after  ${clipped(after_texts)}`)
	if (duplicates.length)
		console.log(`[pixels]   a bubble appears twice: ${clipped(duplicates)}`)
	console.log(
		`[pixels]   stamps: ${before_marks.length} before, ${after_marks.length} after — ` +
			`re-mounted ${remounted.length}` +
			(remounted.length ? ` [${remounted.map((m) => m.mark).join(", ")}]` : "") +
			(duplicates.length ? `; a bubble appears twice (${duplicates.length})` : "")
	)
	console.log(`[pixels]   request log (from before the click, ${log.length} requests):`)
	for (const r of log)
		console.log(
			`[pixels]     ${r.method} ${r.status ?? "—"} ${r.url}` +
				(r.post ? `  post=${r.post.slice(0, 160)}` : "")
		)
	evidence(`drop-middle-${size.name}`, window_)

	// ── what a delete owes, asserted last ──
	const problems = []
	if (after_texts.includes(text))
		problems.push(
			`the dropped message is still in the DOM — ${JSON.stringify(text)} is one of the ` +
				`${after_texts.length} bubbles after the drop`
		)
	if (!patched)
		problems.push("no PATCH to the conversation was seen at all — the act sent nothing")
	else if (patched.status !== 200)
		problems.push(`the box refused the drop (PATCH ${patched.status}): ${patched.body ?? ""}`)
	if (!after_view) problems.push("no view arrived on the page's own socket after the PATCH")
	else {
		if (!drop_key) problems.push(`the PATCH body names no node to drop: ${patched?.post ?? "—"}`)
		else {
			const at = before_keys.indexOf(drop_key)
			if (at === -1)
				problems.push(
					`the dropped key ${drop_key} was not in the view before the drop ` +
						`[${before_keys.join(", ")}]`
				)
			else if (!removed_span(before_keys, after_keys, at))
				problems.push(
					`the messages after the drop did not keep their keys — before ` +
						`[${before_keys.join(", ")}], after [${after_keys.join(", ")}]: a key ` +
						`minted, lost or moved past the dropped one`
				)
		}
	}
	const posts = log.filter(
		(r) =>
			r.method === "POST" &&
			(r.url.endsWith("/messages") || r.url.endsWith("/v1/chat/completions"))
	)
	if (posts.length)
		problems.push(
			`the drop re-sent messages: ${posts.map((r) => `${r.method} ${r.url}`).join(", ")}`
		)
	const span = removed_span(before_texts, after_texts, before_texts.indexOf(text))
	if (!span)
		problems.push(
			`the chat after the drop is not the chat before it minus one span at the dropped ` +
				`message — before ${clipped(before_texts)}, after ${clipped(after_texts)}`
		)
	if (after_marks.length && remounted.length)
		problems.push(
			`${remounted.length} message element(s) were re-mounted (their DOM was rebuilt): ` +
				remounted.map((m) => `${m.mark} “${clip(m.words, 32)}”`).join(", ")
		)
	if (problems.length)
		throw new Error(
			`drop-middle (tavla-chat, ${size.name}): the drop did not land clean —\n  - ` +
				problems.join("\n  - ")
		)
	console.log(`[pixels] drop-middle — tavla-chat, ${size.name}: clean`)
}

// ── 1. the assistant's own chat ─────────────────────────────────────────

async function drive_chat(page, size, shoot, { base, files, evidence }) {
	// **What this walk owes a layout fact for** (the opened ledger, below): the
	// failures are collected where the ledger is drawn and thrown before the
	// next checkpoint, so a broken box ends the run naming itself.
	const ledger_bad = []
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
	// The strip stands from the turn's first frame and *is* the live mark
	// (`Work.svelte`): one spinner where the dots bubble used to pulse.
	await wait_for(page, `!!document.querySelector(".work-strip.live")`, "the turn to be out")
	await page.settle()
	await shoot("pending", size)

	// **Her thinking is behind a tap** (the owner's ask, 2026-09-28: *reasoning
	// should be shown only when asked/clicked/tapped*), and this is the ask. It
	// is opened *while she works*, so the two shots below are of a ledger
	// filling in under its strip; and it is held by place in the log
	// (`App.svelte::work_at`), so it outlives the pending→saved settle — which
	// is what `answer` and `acts-settled` are pictures of.
	await click_last(page, ".work-strip")

	// **A drop under a running turn is the box's refusal to give** (`ends.rs`:
	// 409, "Still answering…"), and it is said where the act was — in the
	// message's opened menu, in red — never a disabled button swallowing it.
	// The ask is the message being dropped; the turn is still running (the
	// answer's own dots are up), so the box is holding the conversation. (The
	// stub holds `slow` ~7 s, which is this window — and the one below, where
	// the pending answer's own menu is opened.)
	await open_msg_menu(page, size, ".msg.user")
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "the message's acts")
	await menu_item(page, "Delete")
	await wait_for(page, `!!document.querySelector(".msg-menu .refusal")`, "the box's refusal")
	await page.settle(200)
	await shoot("drop-refused", size)
	// The refusal has done its job; put the menu away so the rest of the walk
	// is the walk it was.
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// **The same menu across the settle.** The pending answer can be asked
	// about from its first frame, and this walk holds its menu open through the
	// pending→saved swap — the box rekeys the node, the whole `<article>` is
	// rebuilt, and nothing about the menu may move: it is `App.svelte`'s state,
	// by the message's place in the log, not the message's own. The two shots
	// are the same menu: `acts-pending` (the answer still streaming, so Copy is
	// not one of its acts yet) and `acts-settled` (the saved answer, still
	// open). `thinking` and `answer` in this walk carry the open menu on
	// purpose, which is why they are shot here rather than before it.
	await open_msg_menu(page, size, ".msg.assistant")
	// …and the shutter waits for both halves of that claim: the menu open *and*
	// the answer still the box's (`.work-strip.live`, the dots). A camera that
	// fired a frame later would put this name over a picture of another state,
	// which is exactly what this wait is here to prevent.
	await wait_for(
		page,
		`!!document.querySelector(".msg-menu") && !!document.querySelector(".work-strip.live")`,
		"the answer's acts open, while the answer is still pending"
	)
	await page.settle(200)
	await shoot("acts-pending", size)

	await wait_for(
		page,
		`!!document.querySelector(".ledger .thought")`,
		"her thinking, in the ledger she was asked for"
	)
	await page.settle()
	ledger_fits(size, await shoot("thinking", size), "thinking", ledger_bad, true)

	await wait_for(
		page,
		`!!document.querySelector(".msg.assistant .bubble.md") && !document.querySelector(".work-strip.live")`,
		"the answer"
	)
	await page.settle(500)
	await shoot("answer", size)

	// …and the menu is still open, on the node the box saved: no flicker, no
	// re-open, nothing a person's hand would have to do twice.
	await shoot("acts-settled", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// **The ledger survives the settle.** The pending answer's node is rekeyed
	// and the whole `<article>` rebuilt (`turns.rs`), but the open state is the
	// App's, by the message's place in the log: the ledger opened while she
	// worked is still open on her saved answer (`answer` above is that
	// picture). These two clicks are the fold and the unfold, each named for the
	// state it is of — a name that says the opposite is a walk that lies about
	// its own evidence.
	// **The ledger's own layout fact, measured wherever it is drawn** (the
	// owner's report, 2026-10-09, `ledger_fits`): the streaming ledger above
	// owed a box; these two taps are its fold and its unfold, and whichever of
	// them holds the open ledger is measured here — a closed one has no box to
	// overshoot. (`work-open` holds none on this tree: the settle rekeys the
	// answer's node and the open state is keyed by that node
	// (`App.svelte::work_keys`), so the first tap opens and the second closes —
	// the walk's two names say the opposite of what they picture. The finding is
	// the report's; what this check refuses is a box that *is* drawn and runs
	// past the pane.) A broken box fails here, before the walk spends the rest
	// of its evidence.
	await click_last(page, ".work-strip")
	await page.settle()
	ledger_fits(size, await shoot("work-folded", size), "work-folded", ledger_bad, false)
	await click_last(page, ".work-strip")
	await page.settle()
	ledger_fits(size, await shoot("work-open", size), "work-open", ledger_bad, false)
	if (ledger_bad.length)
		throw new Error(
			`the opened ledger does not fit its pane (tavla-chat, ${size.name}):\n  - ` +
				ledger_bad.join("\n  - ")
		)
	if (size.phone) console.log(`[pixels] ledger — tavla-chat, ${size.name}: inside the pane`)

	// ── **The facts in the message** ─────────────────────────────────────
	// What replaced the line under every message: the time inside a person's
	// bubble, the answer's dim head row, the state's mark where a ghost will
	// be — **nothing standing between two messages at all** (`MsgLine.svelte`
	// and its 28px/44px row are gone).
	await shoot("facts", size)
	// …and the menu, opened on the answer: marks with their names, the surface
	// a person deliberately opened.
	await open_msg_menu(page, size, ".msg.assistant")
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "the answer's acts")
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
		`document.querySelectorAll(".msg.assistant .bubble.md").length > ${answers} && !document.querySelector(".work-strip.live")`,
		"the long answer to settle"
	)
	await page.settle(600)
	await scroll_log(page, "bottom")
	await shoot("long-bottom", size)
	await reveal_last(page, ".msg.assistant")
	await shoot("long-top", size)
	await scroll_log(page, "bottom")

	// A tool round: the call is a line *inside her work*, not a card of its own
	// (`docs/ui/plan.md` — a call is her doing something before she answers).
	// While it runs the strip names it in the box's own word (`Work.svelte`'s
	// `.doing`), and the ledger under the strip holds its row.
	await type(page, "What time is it? Use the tool.")
	await submit(page, size)
	await wait_for(page, `!!document.querySelector(".work-strip .doing")`, "the call, named by the box")
	await page.settle()
	await shoot("tool-running", size)
	await wait_for(page, `!document.querySelector(".work-strip.live")`, "the tool round to settle")
	await click_last(page, ".work-strip")
	await page.settle(400)
	await shoot("tool-done", size)

	// A short one: **the bubble that must not stretch**. The strip this
	// replaced was wider than the bubble and forced it wide (`hover-short`,
	// `min-width: 9.75rem`); the time's slot rides the bubble's own last-line
	// tail now and the acts live in its menu, so the bubble keeps its width.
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
		 !document.querySelector(".work-strip.live")`,
		"the short exchange"
	)
	await page.settle(400)
	await shoot("short", size)
	await open_msg_menu(page, size, ".msg.user")
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "the short message's acts")
	await page.settle(200)
	await shoot("acts-short", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// A file rides a message: the chip in the composer, then — on the message —
	// the band's own shape for it (`MediaBand.svelte`: a note is not a picture,
	// so it is a card, and the band is what a message's files are now; the chip
	// is the *composer's* tray, and only the composer's).
	await page.set_files("footer input[type=file]", [files.notes])
	// **A linked chip is a landed one** (`lib/attach.js`: a file still crossing is
	// a plain, unlinked name, and the send button is dark while it does). Asking
	// for a chip at all passed the moment the tray drew one — the send below then
	// went nowhere and the wait after it timed out on a race the machine's load
	// decided.
	await wait_for(
		page,
		`!!document.querySelector("footer .files .file:not(.plain)") &&
		 !document.querySelector("footer .files .spinner")`,
		"the upload to land"
	)
	await page.settle()
	await shoot("attached", size)
	const file_answers = await count(page, ".msg.assistant")
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelector(".msg.user .media .card-name")?.textContent === ` +
			JSON.stringify(files.notes.split("/").pop()),
		"the file on the message"
	)
	// The file's own answer, by the same two halves as above: the answer's node
	// exists, and the dots are gone.
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant").length > ${file_answers} &&
		 !document.querySelector(".work-strip.live")`,
		"the file's answer"
	)
	await page.settle(400)
	await shoot("file-sent", size)

	// **The header, with no `+` and no names** (the owner's rulings, 2026-09-28):
	// the mark that used to stand beside the faces is gone — who is in the chat,
	// its name and its deletion live on the chat's own settings screen, and the
	// header's `⋯` menu is the door — and the row beside the title draws the
	// people as discs alone. This is also the assertion, not only the picture:
	// neither the `+` nor a word of who is in the room is drawn here.
	await wait_for(page, `!document.querySelector(".faces .who")`, "the header's names to be gone")
	await page.settle(300)
	await shoot("header-no-add", size)

	// The header's two menus: what leaves the page, and the effort ladder.
	await page.click(".menu-btn")
	await wait_for(page, `!!document.querySelector(".chat-area header .menu")`, "the ⋯ menu")
	await page.settle()
	await shoot("export-menu", size)
	// A click anywhere else puts a menu away (App's `on_window_click`).
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// **The same menu's first item: the chat's own settings screen.** This is the
	// box's own thread, and her threads are yours alone — `lib/rooms.js::renamable`
	// says yes to a name here — so the field stands; and **her place is the
	// checkmark that says what it does, not a row among the people** (the owner's
	// ruling, 2026-10-04: `ChatSettings.svelte` hands `Members` `box={false}`,
	// `Lyra answers` — one control at the screen's foot — is where her place is
	// asked, and the roster carries the people alone). This walk used to ask for
	// the ticked row she no longer wears; the code is the newer truth, and the
	// assertion follows it.
	await open_chat_settings(page)
	await wait_for(page, `!!document.querySelector(".settings .field input")`, "the name field")
	const box_place = await page.eval(`(() => {
		const answers = document.querySelector(".settings .answers")
		return {
			words: answers?.querySelector(".words")?.textContent?.trim() ?? "",
			on: !!answers?.classList.contains("on"),
			mark: answers?.querySelector(".mark")?.textContent?.trim() ?? "",
			rows: [...document.querySelectorAll(".settings .person .name")].map((n) =>
				(n.textContent || "").trim()
			),
		}
	})()`)
	if (!box_place.words.endsWith("answers") || !box_place.on || box_place.mark !== "✓")
		throw new Error(`the box's own place is not the lit checkmark that answers: ${JSON.stringify(box_place)}`)
	if (box_place.rows.includes(box_place.words.replace(/ answers$/, "")))
		throw new Error(`the box is still a row among the people: ${JSON.stringify(box_place)}`)
	await page.settle()
	await shoot("settings", size)
	// Escape puts the screen away and the chat stands again (the App's ladder: the
	// settings screen is the surface on top while it stands).
	await escape(page)
	await wait_for(page, `!document.querySelector(".settings")`, "the screen to close")
	await page.settle(200)

	await page.click(".effort-btn")
	await page.settle()
	await shoot("effort-menu", size)
	// A rung *other* than the one in force: `thinking_changed` is what draws the
	// notice, and picking the level it already is (the default is `high`) is
	// honestly no change at all. **The notice is this chat's own** (the owner's
	// ruling, 2026-09-28): it stands only where the header is the dial — the box's
	// own threads — so a room with people never wears that band (`Header.svelte`'s
	// gate, the same predicate as the control's).
	await page.click(".effort-menu .menu-item.effort-pick:nth-child(3)")
	await wait_for(page, `!!document.querySelector(".thinking-notice")`, "the effort notice")
	await page.settle()
	await shoot("effort-set", size)

	// ── **The drop of a middle message** — the human's live bug ──────────
	// A saved message with saved messages after it — here the tool question,
	// with the short exchange still sitting after it — dropped through the
	// message's own acts. This is where the flow is *not* a picture: the
	// checkpoint asserts what the drop owes, and a red run is the report.
	await drop_middle(page, size, shoot, {
		text: "What time is it? Use the tool.",
		evidence,
	})

	// ── **The whole album, not the four the collage draws** ─────────────
	//
	// **The owner's report** (2026-10-09), and the fix `8900810f` landed with no
	// browser proof: *I should be able to scroll through all of them, even if
	// they're hidden behind a +6.* Ten pictures in one message — `COLLAGE_MAX`
	// is four, so the band draws a four-tile collage and a `+N` — and a tap on
	// the band, then on the badge, must open the *message's* album every time.
	// Before the fix `lib/open_pictures.js` read the album off the DOM at the
	// tap: the four `<img>`s the collage happened to hold, so the walk ended on
	// the fourth picture and the badge opened nothing at all.
	const ten = files.pictures.map((p) => p.split("/").pop())
	await page.set_files("footer input[type=file]", files.pictures)
	// **A chip is only a message once its record landed** (`lib/attach.js::sendable`
	// — a file still crossing is a plain, unlinked name, and the send button is
	// dark until it isn't). So the wait is on ten linked names, and a refusal
	// ends it early rather than timing out.
	await wait_for(
		page,
		`document.querySelectorAll("footer .files .file:not(.plain)").length === ${ten.length} ||
		 !![...document.querySelectorAll("footer .files .file.error")].length`,
		"the ten pictures to land in the tray",
		60000
	)
	const refused = await page.eval(
		`[...document.querySelectorAll("footer .files .file.error")].map((f) => f.title)`
	)
	if (refused.length) throw new Error(`the ten pictures would not land: ${refused.join(", ")}`)
	const ten_answers = await count(page, ".msg.assistant")
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.user .media .more").length > 0`,
		"the ten-picture message's collage and its +N badge"
	)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant").length > ${ten_answers} &&
		 !document.querySelector(".work-strip.live")`,
		"the ten-picture message's answer"
	)
	await scroll_log(page, "bottom")
	await page.settle(400)
	// The band's own numbers: the four tiles the collage had room for, and the
	// `+N` on the last of them (`m.media.bands` is where the badge's box is
	// measured).
	const many = await shoot("media-many", size)
	// A tap on the collage: the stage opens on the first picture, and its walk
	// must hold the whole message.
	await page.click(".msg.user .media .collage .tile.top")
	await wait_for(page, `!!document.querySelector(".lightbox")`, "the album's lightbox", 60000)
	await wait_for(page, walk_name(ten[0]), `the walk on the first picture (${ten[0]})`, 60000)
	await wait_for(page, LIGHTBOX_LANDED, "the stage's picture to land", 60000)
	await page.settle(300)
	// **Walk it to its own end** — press → until the stage stops taking it, and
	// count the steps: nine is the whole message, and the record the name field
	// names after each step is the message's own order (`walk_name`, never an
	// index).
	let steps = 0
	for (; steps < ten.length - 1; steps++) {
		const on = await page.eval(
			`(() => { const n = document.querySelector(".lightbox .walk.next"); return !!n && !n.disabled })()`
		)
		if (!on) break
		await page.key("ArrowRight", { keyCode: 39 })
		await wait_for(
			page,
			walk_name(ten[steps + 1]),
			`the walk to picture ${steps + 2} (${ten[steps + 1]})`,
			60000
		)
		await page.settle(150)
	}
	const last = await shoot("viewer-many-last", size)
	await page.key("Escape", { keyCode: 27 })
	await wait_for(page, `!document.querySelector(".lightbox")`, "the lightbox to close")
	// The `+N`: a tap there opens the *first* picture the collage hid, not the
	// fourth the overlay sits on. Asked only once the walk holds the whole
	// album — a badge tap after a four-long walk is a second finding, not a
	// second chance.
	let hidden = null
	if (steps === ten.length - 1) {
		await scroll_log(page, "bottom")
		await page.settle(200)
		await page.click(".msg.user .media .more")
		const opened = await page
			.waitFor(walk_name(ten[4]), `the +N to open the first hidden picture (${ten[4]})`, 30000)
			.then(
				() => true,
				() => false
			)
		if (opened) {
			await wait_for(page, LIGHTBOX_LANDED, "the stage's picture to land", 60000)
			await page.settle(300)
			hidden = await shoot("viewer-many-hidden", size)
			await page.key("Escape", { keyCode: 27 })
			await wait_for(page, `!document.querySelector(".lightbox")`, "the lightbox to close again")
		}
	}
	const many_bad = []
	album_walks_all(size, "media-many", many_bad, {
		ten,
		badge: many.media.bands.find((b) => b.more) ?? null,
		reached: steps,
		last: last.media.viewer,
		hidden: hidden?.media.viewer ?? null,
	})
	if (many_bad.length)
		throw new Error(
			`the album a tap opens is not the message's (tavla-chat, ${size.name}):\n  - ` +
				many_bad.join("\n  - ")
		)
	if (size.phone) console.log(`[pixels] many — tavla-chat, ${size.name}: the walk holds all ten`)
}

// ── 2. a room with people ───────────────────────────────────────────────

async function drive_room(page, size, shoot, { base }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await drawer(page)
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item")`, "the drawer's rows")
	await page.settle()
	await shoot("sidebar", size)

	// **The row's own controls are gone entirely** (the owner's ruling,
	// 2026-09-28): a desk used to reveal a pencil and a bin under the hand, and a
	// chat is now renamed and deleted on **its own settings screen** (`⋯` →
	// `Settings`). A row is only a way in; the number is the assertion, and the
	// hover picture is of exactly that absence.
	await wait_for(page, `!document.querySelector(".sidebar .conv-acts")`, "no row acts anywhere")
	if (!size.touch) {
		await hover_last(page, ".sidebar .conv-item:not(.fresh)")
		await shoot("sidebar-hover", size)
		await unhover(page)
	}

	// **A person's row opens the channel you have with them** — a pair has one
	// channel (`docs/tavla.md` §0) — and the header's `+` is gone with the panel
	// it opened: who is in the chat, its name and its deletion live on the chat's
	// own settings screen, and the row beside the title draws faces alone (the
	// owner's ruling: *faces YES, usernames no on that header*).
	await click_row(page, "bob")
	await wait_for(page, `document.body.innerText.includes("bringing the amp")`, "the room's log")
	await wait_for(page, `!document.querySelector(".faces .who")`, "the header's names to be gone")
	// **She stands at the `⋯`, dim** (the owner's ask, 2026-09-28): this pair has
	// her in it, so her lyre is in the header's right cluster and *not* among the
	// faces — which is also the read of the two, one query each.
	await wait_for(
		page,
		`!!document.querySelector(".header-right .lyra-here") && !document.querySelector(".faces .lyra-mark")`,
		"her lyre beside the ⋯, and not among the people"
	)
	await page.settle(400)
	await shoot("header-no-add", size)

	// **A pair's screen is not a participation list** (the owner's ruling): the
	// person is keyed to the person (`lib/rooms.js::pair`), so there is nobody to
	// add and nobody to take out — **no roster, no rows at all** — and the one
	// fact this screen can change stands as a checkmark wearing the words that
	// say what it does (`Lyra answers`).
	await open_chat_settings(page)
	await wait_for(page, `!document.querySelector(".settings .person")`, "no people rows on a pair")
	await wait_for(page, `!!document.querySelector(".settings .answers")`, "her checkmark, the one control")
	await wait_for(page, `!document.querySelector(".settings .field")`, "no name field on a pair")
	await wait_for(
		page,
		`document.querySelector(".settings .answers")?.getAttribute("aria-pressed") === "true"`,
		"the box answering in the seed's channel"
	)
	await page.settle()
	await shoot("settings-pair", size)

	// The checkmark **is** the control: one tap takes her out of the channel (the
	// box's flag on the pair, `lib/rooms.js::assistant_in`) and arms `Save` — the
	// only change a pair allows — and the tap back leaves the screen as it came,
	// unsaved, so the seed's own channel stands untouched.
	await page.click(".settings .answers")
	await wait_for(
		page,
		`document.querySelector(".settings .answers")?.getAttribute("aria-pressed") === "false" &&
			document.querySelector(".settings .act.save")?.disabled === false`,
		"the tap to take her out, and Save armed"
	)
	await page.settle(300)
	await shoot("settings-pair-off", size)
	await page.click(".settings .answers")
	await wait_for(
		page,
		`document.querySelector(".settings .answers")?.getAttribute("aria-pressed") === "true" &&
			document.querySelector(".settings .act.save")?.disabled === true`,
		"the tap back to leave nothing to save"
	)

	// And the deletion the drawer row used to carry: `Delete chat` opens its
	// confirm where the act now stands. **This room is spared** — it is the
	// seed's own channel with bob — so the confirm is opened, pictured and
	// `Keep`t; `tavla-drawer` is where a chat is really tombstoned.
	await page.click(".settings .act.gone")
	await wait_for(page, `!!document.querySelector(".settings .ask")`, "the delete's confirm")
	await page.settle()
	await shoot("settings-delete-ask", size)
	await page.click(".settings .act.keep")
	await wait_for(page, `!document.querySelector(".settings .ask")`, "the confirm to go")

	// **The screen closes onto the chat it was about** (the `✕` on a desk, the
	// back mark on a phone — the one door): the header's own line is where that
	// shows, and it never left the DOM.
	await page.click(".settings .head .leave")
	await wait_for(page, `!document.querySelector(".settings")`, "the screen to close")
	await page.settle(400)
	await shoot("settings-closed", size)

	// **A row you are not in** carries nothing of its own any more: the pencil
	// and the bin a desk used to reveal under the hand are gone from every row
	// (`ConvRow.svelte` — a chat is renamed and deleted on its own settings
	// screen), and the numbers say it — `.sidebar .conv-item .conv-acts` is
	// absent. This is the checkpoint where the row you are in is not the first
	// one. The box's own thread is hers alone (`lib/rooms.js`, `lyra_rows`): the
	// Lyra tab opens it, and the drawer then stands on People with bob's row —
	// the chat you have left — not active.
	await drawer(page)
	await tab(page, "lyra")
	await click_row_at(page, ".sidebar .conv-item.box")
	await wait_for(
		page,
		`document.querySelector(".chat-area header h1")?.textContent.includes("ride home")`,
		"the other chat to be open"
	)
	await drawer(page)
	await tab(page, "people")
	await page.settle(400)
	await shoot("drawer-other", size)

	// **A draft belongs to the chat it was typed in** (App's `drop_draft`): half
	// a line typed here does not ride into the room — the composer stands blank
	// in the room's own pictures, which is where it would have shown up.
	await type(page, "half a thought about the amp")

	// Open the seeded room from its row: **a pair has one channel**
	// (`docs/tavla.md` §0), so `bob`'s row *is* alice's room with him — the
	// people's half of the drawer names a chat by who it is with
	// (`lib/rooms.js::row_title`), with the last thing said as its second line.
	await click_row(page, "bob")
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

	// Somebody else's message: on the left, where their bubble is — its acts
	// are behind the hand, and the menu offers Copy and nothing else: their
	// words are not yours to drop (`lib/acts.js`).
	await open_msg_menu(page, size, ".msg.user.other")
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "their message's acts")
	await page.settle(200)
	await shoot("acts-other", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// The screen over the room, **on a pair**: no roster — the person is keyed to
	// the person (`lib/rooms.js::pair`) — so the one control it holds is her
	// checkmark, and there is no name field (`renamable`).
	await open_chat_settings(page)
	await wait_for(page, `!!document.querySelector(".settings .answers")`, "her checkmark")
	await wait_for(page, `!document.querySelector(".settings .person")`, "no people rows on a pair")
	await wait_for(page, `!document.querySelector(".settings .field")`, "no name field on a pair")
	await page.settle()
	await shoot("settings-box", size)
	// The box's own name, as the checkmark's words say it — never assumed (the
	// words are `<name> answers`, so the name is what stands before them).
	const assistant = await page.eval(
		`(document.querySelector(".settings .answers .words")?.textContent ?? "")
			.replace(/\\s+answers\\s*$/, "")
			.trim()`
	)
	if (!assistant) throw new Error("the screen's checkmark has no box name")

	// The box out: the effort row goes with her (a room she is not in has no
	// thinking to set — and in a room with people the dial lives *here*,
	// `Effort.svelte`: her own threads keep it in the header, a people room wears
	// it on this screen, so the header is not where this is read), the hint goes,
	// the faces lose one. The checkmark is the one control a pair allows and the
	// `Save` is the act — `store/room.js::set_room` is what makes her place true
	// for everyone.
	await wait_for(
		page,
		`!!document.querySelector(".settings .field .effort-btn")`,
		"the effort row while she is in the room"
	)
	await page.click(".settings .answers")
	await wait_for(
		page,
		`document.querySelector(".settings .act.save")?.disabled === false`,
		"a change to save"
	)
	await page.click(".settings .act.save")
	await wait_for(
		page,
		`!document.querySelector(".settings")`,
		"the box to leave the room"
	)
	await page.settle(600)
	await shoot("no-box", size)

	// …and back in, so the room is whole for the turn.
	await open_chat_settings(page)
	await wait_for(page, `!!document.querySelector(".settings .answers")`, "her checkmark again")
	await wait_for(
		page,
		`!document.querySelector(".settings .effort-btn")`,
		"no dial while she is out of the room"
	)
	await page.click(".settings .answers")
	await wait_for(
		page,
		`document.querySelector(".settings .act.save")?.disabled === false`,
		"the change to save"
	)
	await page.click(".settings .act.save")
	await wait_for(
		page,
		`!document.querySelector(".settings")`,
		"the box back in the room"
	)
	await page.settle(600)
	await shoot("box-back", size)

	// A mention: in a room the box speaks only when named, and the composer
	// does not wait for it (`composer_wait` is the one-to-one's).
	await type(page, `@${assistant} — take it slow, and summarise the morning for ${BOB}.`)
	await submit(page, size)
	await wait_for(page, `!!document.querySelector(".work-strip.live")`, "the mention's turn")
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

	await wait_for(page, `!document.querySelector(".work-strip.live")`, "the mention's answer")
	await page.settle(500)
	await scroll_log(page, "bottom")
	await shoot("mention-answer", size)
	// The box's own answer, in a room: its menu offers what a room allows
	// (copy, no retry — forking a room is everybody's history, `docs/tavla.md`
	// §2), and its head row carries the name the box answers to beside the
	// time.
	await open_msg_menu(page, size, ".msg.assistant")
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "the box's acts")
	await page.settle(200)
	await shoot("acts-mention", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)
}

// ── 3. the phone ────────────────────────────────────────────────────────

/**
 * **The phone's own walk, and the ruling's** (the owner, 2026-09-27): touch
 * decides everything and width decides nothing. The app opens on the **list**
 * — a screen of chats: the search and the rows, `People | Lyra` at its floor,
 * the chat behind it standing down (nothing slides, so nothing wears a
 * backdrop and nothing has an ✕). A tap on a row **enters the chat** (the
 * chat takes the screen), the header's back mark — `←`, where a desk has `☰`
 * — **returns to the list**, and the browser's own back lands on the same
 * entry. Run it with the touch sizes (`--sizes 390x844,360x800`).
 */
async function drive_narrow(page, size, shoot, { base, files }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")

	// **Home is the list.** The strip is at its floor, the list is the whole
	// island (not a panel beside a chat), and the chat is in the DOM and
	// standing down — `visibility`, so its scroll and its draft survive the trip.
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item")`, "the list's rows")
	await wait_for(page, `!!document.querySelector(".sidebar .swap")`, "the switcher")
	// The two halves of the ruling, asked separately so a red run names the one
	// that broke: the list is the screen (the chat standing down behind it, not
	// off the page — its scroll has to survive the trip), and the strip is the
	// list's floor, at the bottom of a list that is the whole island.
	await wait_for(
		page,
		`(() => {
			const main = document.querySelector("main.tavla")
			const area = document.querySelector(".chat-area")
			return !!main && !!area && main.classList.contains("list-front") &&
				getComputedStyle(area).visibility === "hidden"
		})()`,
		"the phone's list in front, the chat standing down"
	)
	await wait_for(
		page,
		`(() => {
			const main = document.querySelector("main.tavla")
			const swap = document.querySelector(".sidebar .swap")
			const bar = document.querySelector(".sidebar")
			if (!main || !swap || !bar) return false
			const m = main.getBoundingClientRect()
			const s = swap.getBoundingClientRect()
			const b = bar.getBoundingClientRect()
			return s.bottom <= m.bottom + 1 && s.top > m.top + m.height / 2 && b.width >= m.width - 1
		})()`,
		"the strip at the list's floor, the list the whole island"
	)
	await page.settle()
	await shoot("list", size)

	// Search: the answers replace the list while a query is in it — and **the
	// field filters the list you are in**: the Lyra tab asks the box
	// (`search_chats`), so the query is one of her threads' own words. A query
	// with no answer is a struck magnifier, not a sentence
	// (`docs/ui/plan.md` §The chat's own silence); the words are its title.
	await tab(page, "lyra")
	await search(page, "weather")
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
	await shoot("list-cleared", size)

	// **A tap enters the chat.** The row is the box's own fresh-thread one at
	// Lyra's foot (`lib/rooms.js::box_door`): it stands on any stack, and it is
	// where every other walk starts too. The list goes with the tap — the chat
	// *is* the screen now, it did not slide over the chats.
	await page.click(".sidebar .conv-item.new-thread")
	await wait_for(page, `!!document.querySelector(".answer-shapes")`, "the box's own, empty chat")
	await wait_for(page, `!document.querySelector(".sidebar")`, "the list gone with the tap")
	await page.settle()
	await shoot("chat", size)

	// The composer grows over several lines, and **Enter is a newline on a
	// touch screen** (`lib/env.js`) — the checkpoint is both: Enter left the
	// words in the field, and Send sent them.
	await type(page, "one line about the amp\nand a second about the van\nand a third about the four o'clock")
	await page.settle()
	await shoot("composer-grown", size)
	// The baseline is what stood there *before* this send: counting the answers
	// after `enter` can count the turn's own pending node, and then the wait
	// below ("more answers than that, and no dots") is a claim the saved answer
	// can never beat — the node is re-keyed, never doubled.
	const sent_answers = await count(page, ".msg.assistant")
	await enter(page)
	await page.settle()
	if ((await count(page, ".msg.user")) === 0) await shoot("enter-newline", size)
	await send(page)
	await wait_for(page, `!!document.querySelector(".msg.user .bubble")`, "the send")
	// The answer, not the beat before its dots: the assistant's own node has to
	// exist *and* the turn's dots be gone (`drive_chat`'s short exchange has the
	// long version of why).
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant").length > ${sent_answers} &&
		 !document.querySelector(".work-strip.live")`,
		"the answer"
	)
	await page.settle(400)
	await shoot("sent", size)

	// A file in the composer at 390.
	await page.set_files("footer input[type=file]", [files.notes])
	// **A linked chip is a landed one** (`lib/attach.js`: a file still crossing is
	// a plain, unlinked name, and the send button is dark while it does). Asking
	// for a chip at all passed the moment the tray drew one — the send below then
	// went nowhere and the wait after it timed out on a race the machine's load
	// decided.
	await wait_for(
		page,
		`!!document.querySelector("footer .files .file:not(.plain)") &&
		 !document.querySelector("footer .files .spinner")`,
		"the upload to land"
	)
	await page.settle()
	await shoot("attached", size)

	// **Back goes to list**: the chat header's own mark, where a desk's `☰`
	// stands. It takes the browser's road (`store/room.js::show_list` pops the
	// entry `enter_chat` pushed, and `App.svelte`'s `popstate` lands on it), so
	// the mark and the system back are one behaviour — and the chat just made
	// waits on the list this comes back to.
	await page.click(".chat-area header .ghost.icon")
	await wait_for(page, `!!document.querySelector("main.tavla.list-front")`, "the list again")
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item")`, "the list's rows")
	await page.settle()
	await shoot("back", size)

	// **An outside landing keeps its ancestors** (the owner's ask: *back should
	// go to the conversation list*, and only then out of the app). A notice's tap
	// is the shell's own navigation — `app/src/bridge.js` clicks a **marked**
	// `<a href>` — so the shell pushes the island's own front (`/app/tavla`) under
	// the target before the island enters the chat. Here the member stands on the
	// held room's **list** (the bar still reads `?c=<room>` from the last visit,
	// `store/views.js::keep_room`), and the notice lands on that same room: the
	// landing must push anyway — the list is not the room, and a landing that
	// *skipped* because the URL matched would give Back nothing to reach.
	const room = await page.eval(`new URLSearchParams(location.search).get("c")`)
	if (!room) throw new Error("no room in the bar to land a link on")
	const land_a_link = () =>
		page.eval(`(() => {
			const a = document.createElement("a")
			a.href = ${JSON.stringify(TAVLA)} + "?c=" + ${JSON.stringify(room)}
			a.dataset.landing = "outside"
			document.body.appendChild(a)
			a.click()
			a.remove()
			return true
		})()`)
	await land_a_link()
	await wait_for(page, `!document.querySelector(".sidebar")`, "the chat the notice entered")
	await page.settle()
	await shoot("link-landed", size)

	// The chain is real, not just the one Back: the island's own front
	// (`/app/tavla`) stands beneath the surface in the browser's own history, so
	// Back has the list to land on before the app is ever left.
	const hist = await page.cmd("Page.getNavigationHistory")
	const under = hist.entries.slice(0, hist.currentIndex).map((e) => new URL(e.url).pathname)
	if (!under.includes(TAVLA))
		throw new Error(`no island front under the landing: ${JSON.stringify(hist.entries.map((e) => new URL(e.url).pathname + new URL(e.url).search))}`)

	// The **system** Back, the road the header's mark and the browser share: a
	// real history traversal (`Page.goBack`, `cdp.mjs`), not the `history.back()`
	// the app writes. It must land on the list the chat stands on.
	await page.goBack()
	await wait_for(
		page,
		`!!document.querySelector("main.tavla.list-front")`,
		"the list under the link-landed chat"
	)
	await page.settle()
	await shoot("after-system-back", size)

	// **A row enters an existing chat the same way**: the thread this walk made
	// is the newest row among hers (the list is newest first), and it opens on
	// the words it holds.
	await click_row_at(page, ".sidebar .conv-item.box", 0)
	await wait_for(page, `!document.querySelector(".sidebar")`, "the chat again")
	await wait_for(
		page,
		`!!document.querySelector(".log")?.innerText.includes("one line about the amp")`,
		"the same chat, its own words in it"
	)
	await page.settle()
	await shoot("re-entered", size)

	// **The soft keyboard is a layout change, not a hand** (the owner's bug: the
	// scroll pin is a coin flip when the keyboard opens). Android pads the
	// activity by the IME inset (`MainActivity.kt`, `adjustResize`), so the pane
	// and the `.log` shrink under the reader; the browser's own
	// bring-the-field-into-view then raises a scroll. The log is parked at its
	// tail after the row's tap entered this chat, and a viewport that shrinks
	// must leave it there — `lib/autoscroll.js` records that the reader was
	// pinned and re-pins them (`keep_tail`), where the near-the-bottom net alone
	// read the keyboard's own height as having scrolled away.
	const tail_gap = () =>
		page.eval(`(() => {
			const l = document.querySelector(".log")
			return l ? Math.round(l.scrollHeight - l.scrollTop - l.clientHeight) : null
		})()`)
	const before = await tail_gap()
	if (before === null) throw new Error("no .log to keep the tail of")
	if (before > 8) throw new Error(`the log was not at its tail to begin with: ${before}px from it`)
	const shrank = { width: size.width, height: Math.max(300, size.height - 320), touch: true }
	await page.set_viewport(shrank)
	await page.settle()
	const after = await tail_gap()
	if (after > 8)
		throw new Error(`the log lost its tail when the viewport shrank: ${after}px from it`)
	await shoot("keyboard-shrunk", shrank)
	await page.set_viewport(size)

	// **The warm same-chat tap does nothing** (the owner's suppression): the app
	// already stands on the room's surface, so the landing must not stack a front
	// and a target for nothing — and Back still reaches the list, because every
	// other road in obeyed the invariant (*no surface entry without its ancestors
	// beneath it*).
	const before_len = (await page.cmd("Page.getNavigationHistory")).entries.length
	await land_a_link()
	await page.settle()
	const after_len = (await page.cmd("Page.getNavigationHistory")).entries.length
	if (after_len !== before_len)
		throw new Error(`the warm same-chat tap moved the history: ${before_len} → ${after_len}`)
	if (await page.eval(`!!document.querySelector(".sidebar")`))
		throw new Error("the warm same-chat tap left the chat")
	await shoot("same-chat-tap", size)
	await page.goBack()
	await wait_for(
		page,
		`!!document.querySelector("main.tavla.list-front")`,
		"the list under the warm same-chat tap"
	)
	await page.settle()
	await shoot("after-warm-back", size)
}

// ── 4. the drawer's own question ────────────────────────────────────────

/**
 * **The drawer as one switcher over two partitions** (the owner's ruling):
 * *People* is the household — one row per person, always standing, the channel
 * you have with them where there is one and a fresh draft where there is not —
 * and *Lyra* is the box's own threads, each reading **its own name**, never
 * the repeated `Lyra` a whole tab of them would read. The partitions are
 * absolute: her threads never stand among people, and a person's or a group's
 * row never stands among her threads. The seed lands a second person for the
 * fresh row (`tavla_seed`'s `roster_extra`: `milo`, a real member with no
 * conversation) and the box's own thread for her tab.
 */
async function drive_drawer(page, size, shoot, { base }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await drawer(page)
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item")`, "the drawer's rows")
	await page.settle()

	// The drawer's head (`Switcher.svelte`): the two destinations in words —
	// `People | Lyra` — at the list column's top wherever the drawer is a
	// column, and at the thumb line under the list on a takeover. One component,
	// placed by size, and the destination in force is marked.
	await wait_for(page, `!!document.querySelector(".sidebar .swap .people")`, "the drawer's head")
	await shoot("head", size)

	// **People**: one row per person, always standing. bob's row is the channel
	// alice has with him — the seed's room, its last line and its stamp under the
	// name — and milo's is a fresh one: a tap from a chat, no second line and no
	// time because there is none yet.
	await wait_for(
		page,
		`!!document.querySelector(".sidebar .conv-item .conv-preview")`,
		"the channel's own second line"
	)
	await wait_for(
		page,
		`!!document.querySelector(".sidebar .conv-item.fresh:not(.new-group)")`,
		"the fresh row of somebody with no channel"
	)
	// The rows fit the column they stand in — the shape's own guard, at the
	// checkpoint where a name, a last line and a stamp share one row.
	await rows_fit(page)
	await page.settle()
	await shoot("people", size)

	// **A person you have no channel with** starts a draft: milo's row taps
	// straight into one — nothing is saved until the first send
	// (`store/room.js`'s `hold_room`) — and the header says whose chat this is.
	await click_row(page, "milo")
	await wait_for(
		page,
		`document.querySelector(".chat-area header h1")?.textContent?.trim() === "milo"`,
		"the draft with milo"
	)
	await page.settle(400)
	await shoot("person-draft", size)

	// …and a person you *have* a channel with opens it — **a pair has one
	// channel** (`docs/tavla.md` §0), so `bob`'s row *is* that channel: the room
	// the seed made, the box in it as a flag. The log's own words say which chat
	// this is (a drawer-wide search would pass on the row's own preview).
	await drawer(page)
	await click_row(page, "bob")
	await wait_for(
		page,
		`!!document.querySelector(".log")?.innerText.includes("bringing the amp")`,
		"bob's row"
	)
	await page.settle(400)
	await shoot("person-open", size)

	// **Lyra**: her threads, each reading its own name (`lib/rooms.js`,
	// `lyra_title`: the box's `title`, which is the name you gave it or the
	// first thing said) — no two of them wear one name, which is the whole
	// ruling — and the fresh-thread row at the foot.
	await drawer(page)
	await tab(page, "lyra")
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item.box")`, "her threads")
	await wait_for(
		page,
		`(() => {
			const rows = [...document.querySelectorAll(".sidebar .conv-item.box .conv-title")]
			return rows.length > 0 && new Set(rows.map((t) => t.textContent.trim())).size === rows.length
		})()`,
		"each thread its own name"
	)
	await wait_for(
		page,
		`!!document.querySelector(".sidebar .conv-item.new-thread")`,
		"the fresh-thread row at her list's foot"
	)
	// Her rows read a whole first line where there is no name (`lyra_title`) —
	// the longest titles the drawer draws, so the same guard stands here.
	await rows_fit(page)
	await page.settle()
	await shoot("lyra", size)

	// Her *oldest* thread is the seed's own — `-1`, from the bottom, because
	// this walk's own second thread (below) outlives the size that made it — and
	// the log's own words say which of her chats this is.
	await click_row_at(page, ".sidebar .conv-item.box", -1)
	await wait_for(
		page,
		`!!document.querySelector(".log")?.innerText.includes("ride home")`,
		"the box's own chat"
	)
	await page.settle(400)
	await shoot("box-open", size)

	// **A second thread with the box is reachable** — the ruling that made her
	// fresh-thread row stand always: the box is a place to work, many threads.
	// The row has no second line and no acts; a tap opens a fresh thread, the
	// send makes it real, and it takes its own row beside the thread that was
	// already there — the old row stays. `long` asks the stub for the long
	// markdown answer, and the line carries a **minted word** besides: the box
	// titles a thread from its first line (`conversation::view::title`), so two
	// sizes — or two runs against a kept stack — typing one sentence would leave
	// two threads wearing one name, which is exactly what `each thread its own
	// name` asserts cannot stand. (Measured: the same walk without the mint is
	// red at the third size, on the untouched lane too.)
	// The list is asked for first: on a phone the row click above left it behind
	// (entering a chat *is* leaving the list there), and this count is of rows
	// standing on the list either way.
	await drawer(page)
	const box_rows = await count(page, ".sidebar .conv-item.box")
	await page.click(".sidebar .conv-item.new-thread")
	await wait_for(page, `!!document.querySelector(".answer-shapes")`, "a fresh thread with the box")
	await type(page, `one more thing — make it a long one ${mint()}`)
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant .bubble.md").length > 0 &&
		 !document.querySelector(".work-strip.live")`,
		"the fresh thread's answer"
	)
	await drawer(page)
	await wait_for(
		page,
		`document.querySelectorAll(".sidebar .conv-item.box").length > ${box_rows}`,
		"the new thread's own row, beside the old"
	)
	await page.settle(500)
	await shoot("second-thread", size)

	// ── **The People tab's floor: `New group chat`** ──────────────────────
	// (the owner's ruling, 2026-09-28): a group is *started* by picking people,
	// which is not the same act as editing a room you are in — the row stands in
	// the same floor slot as Lyra's new-thread row (`lib/rooms.js::people_rows`,
	// `NEW_GROUP`), and its small picker takes the list's place inside
	// `nav.conv-list` (`NewGroup.svelte`).
	await tab(page, "people")
	await wait_for(
		page,
		`!!document.querySelector(".sidebar .conv-item.new-group")`,
		"the group door at the list's foot"
	)
	await page.settle()
	await shoot("group-door", size)
	await page.click(".sidebar .conv-item.new-group")
	await wait_for(page, `!!document.querySelector(".new-group .person")`, "the group picker's ticks")
	// **She is not on this door** (the owner's ruling, 2026-09-28: *Lyra
	// shouldn't appear on the group chat creation*): the flow picks people, and
	// her row's mark is the number that says so — absent here, drawn on the
	// room's own settings screen below.
	await wait_for(page, `!document.querySelector(".new-group .lyra-mark")`, "no box among the door's rows")
	// **The way out stands where the door did** (the same ruling): the ✕ at the
	// picker's top was a reach up the screen on a phone, so it is gone and the
	// row that opened the picker now says how to leave — the drawer's own floor,
	// the shape the door wore (`lib/rooms.js::EXIT_GROUP`). Both readings are
	// walked: out with it (nothing was held to let go), and back in to pick.
	await wait_for(page, `!document.querySelector(".new-group .close")`, "no ✕ in the picker's head")
	await wait_for(
		page,
		`document.querySelector(".sidebar .conv-item.new-group .conv-title")?.textContent?.trim() ===
			"Exit new group chat"`,
		"the drawer's own row, saying how to leave"
	)
	await page.settle()
	await shoot("group-exit", size)
	await page.click(".sidebar .conv-item.new-group")
	await wait_for(page, `!document.querySelector(".new-group .confirm")`, "the picker to go, nothing held")
	await page.click(".sidebar .conv-item.new-group")
	await wait_for(page, `!!document.querySelector(".new-group .confirm")`, "the picker back")
	await page.settle()
	await shoot("group-picker", size)

	// **The room's own name, typed where it is born** (the owner's ask,
	// 2026-09-28: *group chat name*): the picker's field, read by the box where
	// it mints the room (`ends.rs::born_title`, cleaned like a rename), so the
	// chat the first send makes is already named and nothing renames it after —
	// and **the draft's own header wears it too**, off the pickup the confirm
	// left behind (`lib/rooms.js::born_title`: a draft is not a room yet, and the
	// name it was given is what there is to call it by, not the people it is not
	// yet named after).
	await page.eval(`(() => {
		const el = document.querySelector(".new-group .name")
		el.focus()
		el.value = "the lake plan"
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)

	// Two people besides you or more (`lib/rooms.js::group_ready`), so the
	// confirm waits for the second name: bob and milo. **The group is born
	// without her** (the owner's ruling, 2026-09-28: *group chats shouldn't be
	// created with Lyra already in them*): the picker carries `assistant: false`,
	// and whether she answers is asked afterwards on the room's own settings
	// screen — the checkmark, below.
	await click_text(page, ".new-group .person", BOB)
	await click_text(page, ".new-group .person", MILO)
	await wait_for(
		page,
		`document.querySelector(".new-group .confirm")?.disabled === false`,
		"the two ticks to arm the confirm"
	)
	await page.settle()
	await shoot("group-ticks", size)
	await page.click(".new-group .confirm")
	await wait_for(
		page,
		`(() => document.querySelector(".chat-area header h1")?.textContent?.trim() ?? "") === "the lake plan"`,
		"the draft wearing the name the picker gave it"
	)
	await page.settle(400)
	await shoot("group-draft", size)

	// **The first send is what makes the group real** (`store/room.js`'s
	// `hold_room`: nothing is saved before it) — and that is also what draws the
	// header's `⋯`, the settings screen's one door (`exportable`,
	// `Header.svelte`).
	await type(page, "the three of us, then — a group of our own")
	await submit(page, size)
	await wait_for(page, `document.querySelectorAll(".msg.user").length > 0`, "the first line saved")
	await wait_for(page, `!!document.querySelector(".menu-btn")`, "the chat to exist")
	await wait_for(
		page,
		`(() => document.querySelector(".chat-area header h1")?.textContent ?? "").includes("the lake plan")`,
		"the room named at its birth, by the picker's own field"
	)
	await page.settle(500)
	await shoot("group-created", size)

	// **The group's name is its own** (`lib/rooms.js::renamable`: a group, so a
	// name is read — where the pair in `tavla-room` had no field): the field
	// stands here, already wearing the name the picker gave it (the birth's own
	// — `ends.rs::born_title`), and a *rename* is typed over it, `Save` closing
	// the screen onto the header wearing the new one.
	await open_chat_settings(page)
	await wait_for(page, `!!document.querySelector(".settings .field input")`, "the name field")
	// **Her place is asked here, and only here** (the owner's ruling): a checkmark
	// with the words that say what it does — *Lyra answers* — standing above the
	// room's people and never among them (the roster is people only,
	// `Members.svelte`'s `box={false}`), and **off**, because the group was born
	// without her.
	await wait_for(
		page,
		`document.querySelector(".settings .answers")?.getAttribute("aria-pressed") === "false" &&
			!document.querySelector(".settings .person .lyra-mark")`,
		"her checkmark, off, and no box row among the room's people"
	)
	await page.settle()
	await shoot("group-settings", size)
	await page.eval(`(() => {
		const el = document.querySelector(".settings .field input")
		el.focus()
		el.value = "the amp crew"
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
	await wait_for(
		page,
		`document.querySelector(".settings .act.save")?.disabled === false`,
		"the name to save"
	)
	await page.click(".settings .act.save")
	await wait_for(
		page,
		`document.querySelector(".chat-area header h1")?.textContent?.trim() === "the amp crew"`,
		"the header wearing the name"
	)
	await page.settle(400)
	await shoot("group-named", size)

	// And the deletion, on **this throwaway group only** (`Delete chat` →
	// `Delete`, the confirm the drawer row used to ask): the seeded room and the
	// box's own threads are not this walk's to tombstone.
	await open_chat_settings(page)
	await page.click(".settings .act.gone")
	await wait_for(page, `!!document.querySelector(".settings .ask")`, "the delete's confirm")
	await page.settle()
	await shoot("group-delete-ask", size)
	await page.click(".settings .act.yes")
	await wait_for(page, `!document.querySelector(".settings")`, "the group's tombstone")
	await page.settle(600)
	await shoot("group-deleted", size)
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
			`!!document.querySelector(".bubble.error") || (!document.querySelector(".work-strip.live") && /Upstream error|Couldn't reach the model|Lost the connection|didn't answer/.test(document.body.innerText))`,
			"the refusal"
		)
		await page.settle(400)
		await shoot("refused", size)

		// A model that answers with nothing is a different sentence, and it is
		// the same shape (the answer the box saved). **The same chat**, on
		// purpose: this checkpoint is about the answer's shape, not about a new
		// conversation — and `fresh_chat` left this walk in a thread of hers.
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
	// The row lives in the drawer, and a phone size left the list behind at
	// `fresh_chat` (the tap on a row entered the chat — the list *is* the other
	// screen there; a size that follows another keeps whatever drawer the
	// earlier one left, and this walk's second size used to pass on the first
	// one's open drawer). Open it here, and stand on the Lyra tab, so the walk
	// does not care which size came first: the box's threads wear `.box`
	// (`lib/rooms.js`, `lyra_rows`), and the fresh-thread row —
	// `.fresh.new-thread` — is where another begins, not one of hers.
	await drawer(page)
	await tab(page, "lyra")
	await click_row_at(page, ".sidebar .conv-item.box")
	await wait_for(page, `!!document.querySelector(".msg")`, "the last-known transcript")
	await page.settle(1500)
	await shoot("offline", size)

	// A send into a dead box. Through nginx the death is a *status*: the POST
	// comes back 502, so `sync.js` reads it as a refusal — the words return to
	// the composer and the room says "Couldn't reach the box just now." (a red
	// bubble). The queue's own clock mark (`docs/tavla.md` §9 P8, the time's
	// slot's `Waiting to send.` a hover away) wants a door that does not answer
	// at all — a *transport* failure (`tavla-acts` pauses the door for that
	// one). The wait takes either: the state mark or the refusal's sentence.
	await type(page, "anyone there?")
	await submit(page, size)
	await wait_for(
		page,
		`!!document.querySelector(".state-mark") || !!document.querySelector(".bubble.error")`,
		"the send's own mark"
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

/** The inspector's name input, as the walk's own proof: it holds the record's
 *  own name, filled when the record is ours (`Inspector.svelte`). */
const walk_name = (name) =>
	`document.querySelector(".lightbox .inspector .name")?.value === ${JSON.stringify(name)}`

/** The walk's two ends and the name in the inspector, as one record. */
const WALK = `(() => {
	const lb = document.querySelector(".lightbox")
	return lb && {
		name: lb.querySelector(".inspector .name")?.value ?? null,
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
	const close = lb.querySelector(".stage .close")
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
	// **The room is opened by its own id** (`?c=<id>` — the app's own road,
	// `store.js`'s `room_in`), not by its words: the drawer names every row by
	// who the chat is with now, and this room and the seeded one-to-one are both
	// "bob" — two chats with the same person, told apart by their last line.
	// Nothing here is about the drawer; the header is where the room's title
	// stands, and the wait below is on that.
	await page.goto(`${base}${TAVLA}?c=${corpus.media.room}`)
	await wait_for(page, alive, "the island")
	await wait_for(
		page,
		`document.querySelector(".chat-area header h1")?.textContent?.includes(${JSON.stringify(corpus.media.title)})`,
		"the media room open"
	)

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

	// 1. the ✕ — the disc in the stage's corner, clicked at its own centre
	probes.close = {
		hit: hit?.close ?? null,
		...(await closes(() => page.click(".lightbox .stage .close"), "the ✕ to close it")),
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
	// The record's own name is in the inspector's field, so the walk is read, not
	// assumed — and the box's whole library (nine records) could never end in
	// three.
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
 * Write the small files a walk attaches (a text file, a picture, and a
 * message's worth of pictures), and answer their paths. Written where the
 * pictures go, so the evidence and its input sit together. The notes and the
 * photo are tiny: one paragraph of markdown, and a 96×64 wash from `seed.mjs`'s
 * own encoder. The ten are `many_pngs` — one width each, so each is its own
 * record (`tavla-chat`'s band sends all ten as one message).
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
	// **Ten pictures for one message**: named in the order the message sends
	// them, because the lightbox's name field says which record the walk is *on*
	// and that name — not an index — is the checkpoint's number.
	const pictures = many_pngs().map((bytes, i) => {
		const path = join(at, `walk-many-${String(i + 1).padStart(2, "0")}.png`)
		writeFileSync(path, bytes)
		return path
	})
	return { notes, photo, pictures, dir: at }
}

// ── 6. the message's own facts, and the acts behind the hand ─────────────

/**
 * `tavla-acts` — the human's "lets do ii", drawn.
 *
 * One walk, both hands (see the file's head for the checkpoint list): the
 * facts inside a message, the gutter `⋯` and the menu a right-click and a
 * finger's long-press open, selection mode from the header's `⋯`, and a send
 * that failed — the queued clock, the drain's red `!`, and the acts the `!`
 * opens.
 *
 * The failed half needs a door that does not answer at all: through nginx a
 * dead box is a *status* (502), which `sync.js` reads as a refusal and hands
 * the words back — the queue only exists for a transport failure. So the walk
 * pauses the stack's nginx (`stack pause-door`) while the send goes out, and
 * the send goes to **a room alice is not in** (minted as bob, through the
 * plain door): the drain that follows the door's return is refused with the
 * stranger's 404, once and finally — the one way a message on screen becomes
 * `Didn't send.` (`docs/tavla.md` §9, P8).
 */

async function drive_acts(page, size, shoot, { base, pause_door, resume_door }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await fresh_chat(page, size)

	// Two exchanges: enough messages for a set of three, and both ends of the
	// ruling's own split — a person's bubble and the box's head row.
	await type(page, "One line for the record.")
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant .bubble.md").length > 0 &&
		 !document.querySelector(".work-strip.live")`,
		"the first answer"
	)
	await type(page, "And a second, for the set.")
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant .bubble.md").length > 1 &&
		 !document.querySelector(".work-strip.live")`,
		"the second answer"
	)
	await page.settle(500)
	await scroll_log(page, "bottom")
	await shoot("facts", size)

	// **The words are still the platform's.** A double-click on the answer's
	// prose selects a word — `tavla.selection_text` is that fact, and
	// `user-select` is still `auto` (the human's "ii": nothing may take the
	// selection away) — and the message opens nothing: the acts are behind the
	// *hand*, not in the text. Then the selection is put away, so the pictures
	// after this one are of what they say they are.
	await double_click(page, ".msg.assistant .bubble.md p")
	await shoot("selected-text", size)
	await page.eval(`(() => { window.getSelection()?.removeAllRanges(); return true })()`)
	await page.settle(200)

	if (!size.touch) {
		// The desk's first road: the hand on the message, and the mark at the
		// message's own block's top corner.
		await hover_last(page, ".msg.user")
		await shoot("gutter-hover", size)
		await click_last_at(page, ".msg.user .gutter-act")
		await wait_for(page, `!!document.querySelector(".msg-menu")`, "the gutter's menu")
		await page.settle(200)
		await shoot("menu-hover", size)
		await page.eval(`(() => { document.body.click(); return true })()`)
		await page.settle(200)
		// The second: a right-click anywhere on the message — prose included,
		// because a deliberately opened surface may name its items.
		await right_click(page, ".msg.assistant", "words")
		await wait_for(page, `!!document.querySelector(".msg-menu")`, "the right-click's menu")
		await page.settle(200)
		await shoot("menu-right", size)
		await page.eval(`(() => { document.body.click(); return true })()`)
		await page.settle(200)
	} else {
		// A finger: the long-press on the bubble's own padding opens the acts…
		await long_press(page, ".msg.user .bubble", "padding")
		await wait_for(page, `!!document.querySelector(".msg-menu")`, "the long-press's menu")
		await page.settle(200)
		await shoot("menu-long", size)
		await page.eval(`(() => { document.body.click(); return true })()`)
		await page.settle(200)
		// …and on the words it is the platform's own: no menu stands, and the
		// selection the browser is left holding is the numbers' own proof.
		await long_press(page, ".msg.assistant .bubble.md", "words")
		await sleep(300)
		await shoot("prose-kept", size)
	}

	// ── selection mode: the finger's road, and it works on a desk too ──
	await page.click(".menu-btn")
	await page.settle(150)
	await click_text(page, ".menu .menu-item", "Select messages…")
	await wait_for(page, `!!document.querySelector(".sel-bar")`, "the selection surface")
	await page.settle(200)
	await shoot("select-none", size)
	// **A drag across prose in the mode is still a drag**: the words are the
	// browser's (the numbers carry `selection_text`), and no message is picked
	// under them — the whole of "ii".
	await drag_select(page, ".msg.assistant .bubble.md p")
	await shoot("select-drag", size)
	// One tapped message: the count, and the acts a single one carries.
	await click_last_at(page, ".msg.user")
	await page.settle(200)
	await shoot("select-one", size)
	// And two more — the last answer and the first one — for a set of three:
	// the acts a set can carry, which is where the forks drop out.
	await click_nth(page, ".msg", -1)
	await click_nth(page, ".msg", -3)
	await page.settle(200)
	await shoot("select-three", size)
	// Escape leaves the mode (and takes the picks with it).
	await escape(page)
	await shoot("select-left", size)

	// ── a send that failed: the mark, and the acts that fix it ────────
	if (!pause_door) {
		console.log("[tavla] this run was pointed at a stack it did not raise — no door to pause")
		return
	}
	// **A room alice is not in.** The box answers a stranger's doors the same
	// 404 (`docs/tavla.md` §1), and that is what makes the *drain* refuse for
	// good — the one way a message on screen becomes `Didn't send.`
	// (`docs/tavla.md` §9, P8; a *live* send the box refuses hands the words
	// back to the composer instead, which is `tavla-trouble`'s picture). Bob
	// mints it through the plain door, exactly the way the seed's room was
	// born: a room is started by the send that starts it.
	const bob = await login(base, BOB, BOB_PASS)
	const private_room = mint()
	await call(base, `/tavla/conversations/${private_room}/messages`, {
		method: "POST",
		token: bob,
		body: {
			text: "bob's own room",
			conversation: private_room,
			client_id: mint(),
			members: [BOB],
			assistant: false,
		},
	})
	await page.goto(`${base}${TAVLA}?c=${private_room}`)
	await wait_for(page, alive, "the island")
	await page.settle(300)
	console.log("[tavla] pausing the stack's door — the send that follows is owed")
	await pause_door()
	await sleep(400)
	await type(page, "does anyone hear this?")
	await submit(page, size)
	await wait_for(page, `!!document.querySelector(".state-mark")`, "the queued send's clock")
	await page.settle(400)
	await shoot("queued", size)
	console.log("[tavla] resuming the door — the drain's refusal lands now")
	await resume_door()
	await wait_for(page, `!!document.querySelector(".state-mark.bad")`, "the refused send's `!`", 40000)
	await page.settle(600)
	await shoot("failed", size)
	// **The `!` is the act's own door** (`lib/acts.js`): a refused send opens
	// Send again / Delete, so a failure is never a dead end.
	await click_last_at(page, ".state-mark")
	await wait_for(page, `!!document.querySelector(".msg-menu")`, "the failed send's acts")
	await page.settle(200)
	await shoot("failed-menu", size)
	await menu_item(page, "Send again")
	await wait_for(
		page,
		`!!document.querySelector(".msg-menu .refusal")`,
		"the refusal, said again where the act was"
	)
	await page.settle(300)
	await shoot("failed-again", size)
	await menu_item(page, "Delete")
	await wait_for(page, `!document.querySelector(".state-mark")`, "the message dropped from the queue")
	await page.settle(300)
	await shoot("failed-dropped", size)
}

// ── the day, said once ─────────────────────────────────────────────

/** Bring the nth message to the log's own top edge — the scroll a hand makes
 *  coming back up the log (a *decrease* in scrollTop, which is what raises the
 *  sticky). */
async function scroll_to_msg(page, i) {
	const hit = await page.eval(`(() => {
		const el = document.querySelector(".log")
		const m = document.querySelectorAll(".msg")[${i}]
		if (!el || !m) return false
		el.scrollTop += m.getBoundingClientRect().top - el.getBoundingClientRect().top
		return true
	})()`)
	if (!hit) throw new Error(`no message ${i} to scroll the log to`)
	await page.settle()
}

/**
 * **The picture's facts, read in the page and answered as sentences** (`[]`
 * when they hold): the label rows' own words, one per day, in order; no label
 * inside a day; and **a clock wherever a burst begins and nowhere else** — a
 * reading of that message's own instant in the device's cycle, never a day
 * word, standing above the message it opens (`lib/runs.js::time_marks`).
 *
 * `days` is the seed's own record (`days_seed`): the instants it staged, in the
 * log's own order (`at` null is today's door line, which is really now).
 */
const DAYS_CHECK = (days) => `(() => {
	const bad = []
	const text = (el) => (el?.textContent || "").trim()
	const log = document.querySelector(".log")
	if (!log) return ["no log"]
	const day_of = (secs) => new Date(secs * 1000).toDateString()
	// What each day's label must say, off the seed's own instants: the system's
	// own short date for the older day (lib/time.js::day_label's third form),
	// and the two words for yesterday and today.
	const older = ${days.older_at}
	const yesterday = ${days.yesterday_at}
	const want_label = {}
	want_label[day_of(older)] = new Date(older * 1000).toLocaleDateString()
	want_label[day_of(yesterday)] = "Yesterday"
	want_label[day_of(Math.floor(Date.now() / 1000))] = "Today"

	const labels = [...log.querySelectorAll(".day-label")]
	const order = [...log.children].filter(
		(el) => el.classList.contains("day-label") || el.classList.contains("msg")
	)
	const msgs = order.filter((el) => el.classList.contains("msg"))
	if (msgs.length !== ${days.lines.length}) bad.push("the log holds " + msgs.length + " messages, not ${days.lines.length}")
	if (labels.length !== 3) bad.push("the log holds " + labels.length + " labels, not 3")
	if (!order.length || !order[0].classList.contains("day-label")) bad.push("the log does not open on a day label")

	let held = null
	let prev = null
	/** The last message read, for the burst rule (lib/runs.js::time_marks):
	 *  a clock is stated where the voice changes, a minute or more has passed,
	 *  or the day turns. */
	let held_voice = null
	let held_at = 0
	for (const el of order) {
		if (el.classList.contains("day-label")) {
			// Two labels back to back would say a day with nothing in it.
			if (prev?.classList.contains("day-label")) bad.push("two labels stand together")
			held = text(el)
			prev = el
			continue
		}
		prev = el
		const at = Number(el.dataset.at || 0)
		if (!at) {
			bad.push("a message carries no data-at")
			continue
		}
		const want = want_label[day_of(at)]
		if (want === undefined) bad.push("the message at " + at + " is on no day the seed staged")
		else if (held !== want)
			bad.push("the message at " + at + " stands under " + JSON.stringify(held) + ", not " + JSON.stringify(want))

		// **A clock stands where a burst begins, and nowhere else**
		// (lib/runs.js::time_marks): one voice's messages under a minute apart
		// share their head's clock — so a message inside a burst states none, and a
		// head always states one. Where a clock stands it stands **above** the
		// message's own band, and reads as its own instant: digits and the device's
		// day period, never a day word, its datetime the same second.
		const t = el.querySelector(".at")
		const voice = el.classList.contains("assistant")
			? "box"
			: el.classList.contains("other")
				? "them"
				: "me"
		const head =
			held_voice === null ||
			voice !== held_voice ||
			at - held_at >= 60 ||
			day_of(at) !== day_of(held_at)
		held_voice = voice
		held_at = at
		if (!t) {
			if (head) bad.push("the message at " + at + " opens a burst and says no time")
			continue
		}
		if (!head) bad.push("the message at " + at + " stands inside a burst and still says its time")
		const own = el.querySelector(".band") || el.querySelector(".bubble")
		if (own && t.getBoundingClientRect().bottom > own.getBoundingClientRect().top + 1)
			bad.push("the message at " + at + " stands its clock beside itself, not above")
		const said = text(t)
		const m = /^(\\d{1,2}):(\\d{2})(?: ?([AP]M))?$/i.exec(said)
		const d = new Date(at * 1000)
		if (!m) bad.push("the message at " + at + " says " + JSON.stringify(said) + ", not a clock time")
		else {
			if (Number(m[2]) !== d.getMinutes()) bad.push(JSON.stringify(said) + " is not " + at + "'s minute")
			if (Number(m[1]) % 12 !== d.getHours() % 12) bad.push(JSON.stringify(said) + " is not " + at + "'s hour")
			const period = d.getHours() < 12 ? "AM" : "PM"
			if (m[3] && m[3].toUpperCase() !== period) bad.push(JSON.stringify(said) + " is not " + at + "'s half of the day")
		}
		if (t.getAttribute("datetime") !== d.toISOString()) bad.push(JSON.stringify(said) + "'s datetime is not " + at + "'s own second")
		if (!t.getAttribute("title")) bad.push(JSON.stringify(said) + " has no absolute instant in its title")
	}

	// The three days, in the log's own order.
	const want_order = [want_label[day_of(older)], "Yesterday", "Today"]
	if (labels.length === 3) {
		labels.forEach((el, i) => {
			if (text(el) !== want_order[i])
				bad.push("label " + i + " says " + JSON.stringify(text(el)) + ", not " + JSON.stringify(want_order[i]))
		})
	}
	return bad
})()`

/**
 * What the sticky says and whether it stands, read against the label row of
 * the message at the log's top edge — the same rule, read twice (the sticky
 * must never lie about which message is at the edge).
 */
const STICKY_CHECK = `(() => {
	const log = document.querySelector(".log")
	if (!log) return { err: "no log" }
	const edge = log.getBoundingClientRect().top
	const el = log.querySelector(".day-sticky")
	if (!el) return { err: "no sticky element" }
	const msgs = [...log.querySelectorAll(".msg")]
	const cut = msgs.find((m) => m.getBoundingClientRect().bottom > edge)
	if (!cut) return { err: "no message at the log's edge" }
	const label = [...log.querySelectorAll(".day-label")]
		.filter((l) => l.compareDocumentPosition(cut) & Node.DOCUMENT_POSITION_FOLLOWING)
		.pop()
	// **The plate is the span's own background**, so its height is the one
	// number that says whether the day stands *in* it: the standee is a
	// zero-height flex container, and the default stretch align-items
	// stretched the item to that zero — the plate was its padding alone
	// (a ~10px strip) with the day hung out of the bottom, cut across the top
	// by its own edge (the owner's eye, 2026-09-28, over a photo). A font-size
	// is the line the plate must hold, and the plate owes it padding above and
	// below. Written down either way; the walk judges it while it stands.
	const span = el.querySelector("span")
	const plate = span ? span.getBoundingClientRect() : null
	const line = span ? parseFloat(getComputedStyle(span).fontSize) : 0
	return {
		on: el.classList.contains("on"),
		says: (el.textContent || "").trim(),
		want: label ? (label.textContent || "").trim() : null,
		label_off: label ? label.getBoundingClientRect().bottom <= edge + 1 : null,
		opacity: Number(getComputedStyle(el).opacity),
		at: cut.dataset.at || null,
		plate: plate ? { h: plate.height, line, ok: plate.height >= line * 1.5 } : null,
	}
})()`

/**
 * `tavla-days` — **the day, said once** (the owner's ruling, 2026-09-28): a
 * label row above each day's first message (today, yesterday, and the older
 * date), no label inside a day, **a clock above the message that opens each
 * burst** in the device's cycle — and the same label sticking to the log's top
 * while a hand scrolls back, retired five seconds after the last scroll.
 *
 * The corpus is the three-day thread `days_seed` stages and the plain door
 * adopts; the walk opens it by its own link (`?c=`, the notice's own door),
 * so no drawer act is in the picture. The assertions are the pictures' facts:
 * `DAYS_CHECK` (labels and times) and `STICKY_CHECK` (the sticky against the
 * label row it stands in for), recorded into `measurements.json` before a
 * failure is thrown.
 */
async function drive_days(page, size, shoot, { base, corpus, evidence }) {
	const days = corpus?.days
	if (!days) throw new Error("tavla-days needs the multi-day corpus — a stack this lane raised")

	await page.goto(`${base}${TAVLA}?c=${days.id}`)
	await wait_for(page, alive, "the island")
	// **The link opens the room on either shape** (`lib/screens.js::
	// landing_screen`): a phone's list is home, and a named room steps aside for
	// it — the same move a row's tap makes. No drawer act is in the picture.
	await wait_for(
		page,
		`!!document.querySelector("main.tavla") && !document.querySelector("main.tavla.list-front")`,
		"the chat in front"
	)
	await wait_for(
		page,
		`document.querySelectorAll(".log .day-label").length === 3 &&
		 document.querySelectorAll(".log .msg").length === ${days.lines.length}`,
		"the three days of the thread"
	)
	await page.settle(400)

	// ── the top of the log: the labels stand where they belong ─────────
	await scroll_log(page, "top")
	await shoot("days-top", size)
	const at_top = await page.eval(STICKY_CHECK)
	if (at_top.err) throw new Error(`the log's top: ${at_top.err}`)
	if (at_top.on) throw new Error("the sticky stands over a label row already on screen")
	const bad = await page.eval(DAYS_CHECK(days))
	await evidence("days", { labels: at_top.want, sticky_at_top: at_top })
	if (bad.length) throw new Error(`the days' facts: ${bad.join("; ")}`)
		console.log(
			`[tavla] the day, said once: 3 labels, the older one “${at_top.want}”, and a clock time on every message`
		)

	// A desk hides the time under the hand (`:hover`), so the clock is shown
	// there the way a person shows it — the phone draws it always.
	if (!size.touch) {
		await hover_last(page, ".msg")
		await shoot("days-times", size)
		await unhover(page)
		await page.settle(200)
	}

	// ── scrolled back: the sticky stands with the day it names ────────
	await scroll_log(page, "bottom")
	await page.settle(200)
	await scroll_to_msg(page, 2)
	await wait_for(
		page,
		`!!document.querySelector(".log .day-sticky.on")`,
		"the sticky raised by a scroll back"
	)
	const stood = await page.eval(STICKY_CHECK)
	if (stood.err) throw new Error(`the sticky: ${stood.err}`)
	if (!stood.on || stood.says !== stood.want || !stood.label_off || stood.opacity < 0.5) {
		throw new Error(
			`the sticky does not stand with the edge's day: ${JSON.stringify(stood)}`
		)
	}
	// The day stands **in** its plate, not out of it (`STICKY_CHECK`'s numbers).
	if (!stood.plate?.ok)
		throw new Error(`the day does not stand in its own plate: ${JSON.stringify(stood.plate)}`)
	await shoot("days-back-sticky", size)

	// **Five seconds is the owner's number** (`lib/sticky.js::STICKY_MS`): the
	// walk waits it out — 5.6s, a margin over the five — with no scroll between,
	// and looks again. What it saw is written down either way.
	const waited = 5600
	await sleep(waited)
	await shoot("days-back-quiet", size)
	const quiet = await page.eval(STICKY_CHECK)
	if (quiet.err) throw new Error(`the sticky after the wait: ${quiet.err}`)
	await evidence("sticky", { waited_ms: waited, standing: stood, after: quiet })
	if (quiet.on || quiet.opacity > 0.05)
		throw new Error(`the sticky is still standing ${waited}ms after the last scroll: ${JSON.stringify(quiet)}`)
	console.log(
		`[tavla] the sticky stood on “${stood.says}” and was gone ${waited}ms after the last scroll`
	)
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
		case "tavla-acts":
			return drive_acts(page, size, shoot, ctx)
		case "tavla-days":
			return drive_days(page, size, shoot, ctx)
		default:
			throw new Error(`no tavla walk named ${flow}`)
	}
}
