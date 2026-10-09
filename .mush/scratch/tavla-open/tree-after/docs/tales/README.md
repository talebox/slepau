# The tales

Stories, not documentation. A tale is the system read aloud — something a person follows in bed and *feels*. The facts live in `docs/*.md`; a tale holds the itch, the fire, the relief.

They chain, and every tale links the next one *inside* a sentence, on the phrase that earns it — never a bare "next" at the bottom. The passes that made them are in `CHANGELOG.md`; this file is the guide.

## The arc

One concept per tale, one scene, one transcript or one picture, one joke. A tale is as long as its one scene needs and no longer — in practice roughly 60 to 200 words of prose, with transcripts and maps outside the count. Each tale **introduces** its own words and **leans on** the ones already told — never on one that's still ahead. A tease ahead is words only, never a link. A name links to its note once it's written; the file column is its copy in this directory.

**The road and the side rooms.** Two readers walk the same tales: the one who'll run the box, and the one who'll get a link. The prose is for both and carries the whole meaning; a code block is an illustration the prose stands without, and a reader who skips every one loses nothing.

The road is the chain below, read in order. A **side room** is a tale for whoever wants the bones — the spine, the log, homework, the tiers, the pen. One line offers it, its own first line opens it, and its last line leaves:

> 🚪 Side room: [the spine 🦴](chunk/hagas_parum). Skip it and nothing is lost.

> 🚪 Side room.

> 🚪 Back out: [the morning](chunk/dihiv_zobud).

The road never passes through a side room. Side rooms chain when they are one subject (the bones: 9 → 10 → 11), and every one of them backs out onto the road. A road tale's last link is always the next road tale — until the last one, which ends where the story ends.

**A link never lands behind the reader.** Words may recall an earlier tale as often as they like — "the café again", "one of each thing" — but a link back along the *road* is a dead end in disguise: the tales behind the reader offer no way forward. Two links may look back, and both land somewhere with a way out onto the road: a road tale pointing at the side room whose word it uses (*the exit*'s "homework"), and a side room pointing at the bones it came from (homework's "deserves a spine").

**Tale zero — the box's voice.** The note `Talebox` on the mount, the parent of every other tale: an introduction, not an index. Its closer has two doors, Luka for the one who'll run it, his sister for the one who won't. This README is the writers' guide and lives only in this directory.

| # | tale | file | introduces | leans on |
|---|---|---|---|---|
| 0 | [Talebox](chunk/nivid_barop) | `talebox.md` | the box speaks, and says who it is last: you forget, it doesn't; the trade nobody asked you about; one file on your machine, all of it; two doors out — Luka (1), his sister (22) | — |

**Luka's day — his voice.** The itch, the box, the backup.

| # | tale | file | introduces | leans on |
|---|---|---|---|---|
| 1 | [Luka](chunk/buzup_sazil) | `luka_buzup_sazil.md` | the cloud's rent, the itch; **talebox**, one file, downloaded | — |
| 2 | [Its alive](chunk/pafup_pokol) | `its_alive.md` | the **ceremony**; an owner ("Who's the superuser?"); ten words on two papers — the only part that matters; the address for the phone | one file (1) |
| 3 | [Huh](chunk/govok_mofan) | `huh.md` | behind the address: **notes**, the empty **library** and its timeline, the **log**; the door for people (his sister's) and the other one — the `tale` folder, every note a file; eggs, vim to phone | the address (2) |
| 4 | [The ingestion](chunk/safij_vukid) | `the_ingestion.md` | **ingest**: hand it folders; resume after a closed lid; the second run skips what it's seen and keeps a receipt | the `tale` folder (3) |
| 5 | [The attic](chunk/rurif_sifol) | `the_attic.md` | the **attic**; `hosts/…` as it was, `tree/…` as you shape it; the timeline shows what's dated; a rename is instant, whatever's inside it | ingest (4), library and albums (3) |
| 6 | [The cutover](chunk/lanob_jusit) | `the_cutover.md` | in the box *and* on the same disk; **adopt**: the folder becomes a window, originals set aside; **watch**; a delete on the laptop stays on the laptop | the `tale` folder (3), ingest (4) |

**The night — the box's voice.** Luka asks in bed; the box answers, and says so once.

| # | tale | file | introduces | leans on |
|---|---|---|---|---|
| 7 | [The question](chunk/sanuz_dafuf) | `the_question.md` | "from here on, the box answers for itself"; **one of it**: the stuff vs the nametag; no accidental duplicates | ingest (4), the timeline (3) |
| 8 | [Three hands](chunk/gabah_ditur) | `three_hands.md` | **owner**, **claim**, **tag**; delete is a hand coming off; **bury**; the road goes to the morning (12); the bones are a side room, offered here (9) | notes, albums, the timeline (3); the attic (5); one of it (7) |
| 9 🚪 | [The spine](chunk/hagas_parum) | `the_spine.md` | *side room* — the **spine**: tables and log; "done" means written down; two speeds; in at three hands (8), on to the log (10), out to the morning (12) | the rooms (3), ingest (4) |
| 10 🚪 | [The log gossips](chunk/rinol_jorok) | `the_log_gossips.md` | *side room* — **undo** and a note's steps back; who did what; *the wire*, words only; in at the spine (9), on to homework (11), out to the morning (12) | the spine (9), the `tale` folder (3), the log room (3) |
| 11 🚪 | [Homework](chunk/gobut_kutot) | `homework.md` | *side room* — **homework**: redone, never backed up; truth vs homework; out to the morning (12) behind "go sleep" | the spine (9), one of it (7), three hands (8), gossips (10) |

**Luka's morning — his voice.** The door out, and the map.

| # | tale | file | introduces | leans on |
|---|---|---|---|---|
| 12 | [The exit](chunk/dihiv_zobud) | `the_exit.md` | **export** (`family.tale`), one command one file; drill a restore against it | the box (6), homework (11) |
| 13 | [Alone](chunk/kokam_risil) | `alone.md` | the map, drawn: one box is one house is one fire; a laptop travels; the **invite**, defined at 14; "the box can speak for itself" | the passphrase (2), the whole day |

**The family — the box's voice.** More boxes, more houses, and who gets to write. Every tale carries its map, drawn — each map is the family that tale is about, not a running census.

| # | tale | file | introduces | leans on |
|---|---|---|---|---|
| 14 | [Two boxes, one house](chunk/bajor_finar) | `two_boxes_one_house.md` | the **invite**; the approval is a ceremony; a second box; the map | alone (13), the ceremony (2) |
| 15 | [Copies and spread](chunk/palaf_bisul) | `copies_and_spread.md` | **copies**, **spread** 🪳 — the family's one rule | house (13), two boxes (14) |
| 16 | [The cousin's house](chunk/fikar_nunik) | `the_cousins_house.md` | another house; a box that keeps your things and can't read them; the map; tiers are a side room (20) | spread (15) |
| 17 | [One photo, three boxes](chunk/jopug_zilif) | `one_photo_three_boxes.md` | a box goes dark and comes back; catching up; the map | copies and spread (15), the cousin (16) |
| 18 | [Big disks, little disks](chunk/nahis_gukut) | `big_disks_little_disks.md` | **weight**; **draining** 🍂; the map | the invite (14), copies (15) |
| 19 | [The rucksack](chunk/livin_radup) | `the_rucksack.md` | a **mobile** box; copies that never count; the map; the café again (13), in words; the road ends at lunch (22) | the laptop (13), copies (15) |
| 20 🚪 | [Tiers](chunk/fakid_togog) | `tiers.md` | *side room* — **blind**, **member**, **root**; a key handed over is handed over; the map; in at the cousin (16), on to the pen (21), out to one photo (17) | the cousin (16) |
| 21 🚪 | [The pen](chunk/vubim_rupid) | `the_pen.md` | *side room* — the **document**; the **pen**; root signs, "the first box you set up"; an old copy is cast out; the map; in at tiers (20), out to one photo (17) | the ceremony (14), tiers (20) |

**Lucy — her voice, the end.** The sister who never ran a thing, and what she actually meets today.

| # | tale | file | introduces | leans on |
|---|---|---|---|---|
| 22 | [Lucy](chunk/jijof_tugis) | `lucy.md` | a weird link from her brother; a person's **invite**: pick a password and you're in (`stupidbrother`); the timeline with no days, the empty shelf; a photo of the lasagna, by hand, through an upload button — "what's the point?" The ending stays open: it's the box's homework (OPEN 7) | the invite (14) |

`the_librarian.md` is a draft with no door in the arc yet — OPEN.md names what it promises.

Each file is a copy of a note on the mount. Line 1 is the tale's title and the whole of what a reader reads; the block at the end is the note's machine header — its own id, and its parent, tale zero — and no part of the tale. So a copy of one is the same note wherever it lands, and it says so in its own bytes.

## The voices

- **Luka speaks for himself.** "I", "my", "me". He lives in a terminal, so terminal words are his to use — that's character, not jargon. The narrator never speaks over him.
- **The box answers.** From *The question* on, the box holds the floor whenever the subject is a rule, a promise or a fear: "I" is the box, "you" is its human, "we" is the two of you, and "us" among boxes is the family of me's. Never "the box" from across the room, never "the user".
- **The family season hands the floor back and forth.** Luka reports the evenings — "I asked", "my cousin had a spare disk" — and the box answers with the rules. They share paragraphs; they don't share verbs. Luka's words are the terminal's and the invoice's; the box's are its own.
- **The box is a deadpan, slightly gothic roommate.** Fond of you, honest about death, and convinced the old cloud was a landlord. It keeps a straight face; the emoji does the dark bit.
- **Lucy speaks for herself, last.** The sister who got the link. "My brother", "... ok.", `stupidbrother`, a photo of the lasagna. She has no terminal words and wants none; the box's words reach her only as what she saw on the phone. She's the reader tale zero's second door is for, and her tale says what the phone does today, not what it will.
- **Luka ends where the box begins.** His last aside ("That's me. Cozy.") is the box's first line ("This is you. Cozy.") — the handoff is the echo.

## The rules

- **Cut the narrator.** If a command, a transcript or a picture says it, prose must not — before or after. No explainer above a code block, no recap below a ceremony. And the prose still stands alone: a reader who skips every block gets the whole tale.
- **One beat per paragraph, one line per paragraph.** Short standalone sentences for the hook. Never hard-wrap inside a paragraph.
- **The terminal is a character.** It speaks the first-boot voice: "What do we do?", "Who's the superuser?", "got it", "We're live, have fun!" — a friend, never a form.
- **No jargon leaks.** No "epoch", no key paths, no admin-speak. A domain word appears only where the human meets it, **bold** on first use, once.
- **No spec-sheet voice.** A word is in because a person would say it at 1am, never because it's precise. Out: "on purpose", "load-bearing", "answers to", "the promise the whole house stands on", "typed", "canonical".
- **Emotion is load-bearing.** "Datacenter overlords", 😔, "these words resurrect us" — stakes ride drama and humor, never warnings. Mock villains, small drama: stakes get a cape, never a warning label.
- **The box invites you in; it doesn't describe its plumbing.** No house-anatomy metaphors for internals.
- **Trim the character sheet.** The distro, the hardware, the backstory — cut anything that doesn't feed a beat.
- **"We" at the summit.** The box and its human succeed together.
- **End warm and terse, on the beat.** Not every tale ends on a sign-off. The night's summit ends "We've got this 👌"; `We're live, have fun!` is the ceremony's own last line, read off the first boot, and no tale signs off with it.
- **One joke per tale, at most.** A joke that needs explaining is cut. The emoji is the punchline after a short dry sentence; one ALL-CAPS word for emphasis, rarely; one bold word for a punch.
- **Never an index.** A tale that lists the others is a table of contents with feelings. Links ride the story: what happened, to whom, and the phrase that earns the link.

## The words

The box's vocabulary. Left is banned in the tales; right is the house word, whether or not a tale has needed it yet.

| never | instead | the line it makes |
|---|---|---|
| land, lands | **moves in**, **shows up** | "A photo moves in once." |
| ships | **packs light** 🎒 | — |
| record | **one of it** | "The same photo off two machines, twenty years apart? Still **one of it** 🤝." |
| bytes | **the stuff** | "I go by **the stuff**, not its nametag." |
| drop | **eat** 🫠 | "How do I know it won't just... eat one?" |
| hold, holds, holding | **keep** (the workhorse), **hoard** 🐀 (a big box), **hang on** (a hand) | "It keeps my things and cannot open them." / "Who, exactly, is hanging onto it?" |
| retold, retell | **replay** (the mechanics), **gossip** 🗣️ (the record) | "The log 🪵 gossips." |
| earns its keep | **pays rent** 🧾 | — |
| name (the hand), names (files) | **tag** 🏷️, **nametag** | "owner / claim / tag" |
| names (verb) | **calls out**, **points at** | "ask me, any day, in order, and I'll call them out" |
| sweep | **bury** 🪦 | "Only when you and every note let go do I bury it 🪦." |
| one stroke | **one stab** 🔪 | — |
| roof | **house** | "A second box in the same house is the same fire 💥." |
| household | **house**, **houses** | "Two boxes, one house." |

## The kit

**Bold** the word the box has taken for its own, once, where the human meets it — a definition bolds the word it defines. The rooms you're standing in (notes, the library, the log) stay plain, and so do Luka's commands (`ingest`, `adopt`, `watch`, `undo`, `export`): the transcript already marks them. The arc's bolds are emphasis, not the rule. *Italic scene captions.* One-line `>` asides that land a punch. A table when it's the clearest shape. A title may carry one emoji.

**Art over prose.** ASCII is for what the terminal prints: ceremonies, the fire circle, `◌──[✦]──◌`. A family scene rides a real mermaid map — houses as boxes, the study dashed, the rucksack on a dotted tether — and a picture never replaces a sentence. A map carries no colours of its own (`diagrams.js` draws it in the reader's own light or dark theme); a box's state is an emoji (🙈 🍂 🎒 🔑 ✏️) or a dashed edge.

**Emoji, one per beat.** The house shelf: 🔥 💥 🪳 🍂 🎒 🎟 🤝 🔑 📜 ✏️ 🏘️ 🏠 🚗 🦴 🗑️ 🫸 💨 😴 😇 🫠 🪵 🗣️ 📓 🍝. The dark shelf: 💀 🪦 ⚰️ 🕯️ 👻 🫠 🔪 🐀 🗷️ 🧟. Seasoning, not decoration; the sentence never winks at it. A wave 👋, an aside, a "gently" — allowed. A lecture — never.

**Ellipsis timing.** "Write it on 2 papers... so... TWICE." "Let's not get ahead of ourselves yet... 🤭". The pause is the beat.

**Lines that stay.** "A log that grows forever is a box lying about its size." "There is no once in a while between you and my disk." "Go sleep 😴. We've got this 👌"
