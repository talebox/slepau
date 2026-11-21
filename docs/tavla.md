# tavla — the house's chat

> **Status: decided 2026-09-16; built; swept 2026-09-26 at `c79826f0`.** P1–P9
> of §9 landed 2026-09-16–17, and the generalization with them: the verbs
> (`MembersSet`, `Seen`), the doors (`/messages`, `/seen`, membership, one pen
> per room, the mention chain), the views (`members`/`last`/`unread`,
> `author`/`name`), the web's rooms (the header's faces, the chat's own
> settings screen, the composer's door rule) and the notifications. **The media
> a message carries landed
> 2026-09-27** — the band instead of the chips, the record's own kind instead
> of the name's guess, and kurji's lightbox hosted over the chat (§2, "Media in
> a message"). **The chat's own settings screen landed 2026-09-28**: the
> header's `+` ("Who's in this chat") went, a room you are in is edited on its
> own screen (`Settings` in the header's `⋯` menu — the people, the box's
> place, the name where a name is read, delete-for-everyone), and a group is
> *started* by picking people (`New group chat`, the People tab's floor row,
> `NewGroup.svelte`). §11's ritual is the by-hand gate that has not been
> run; §12 keeps what is honestly left. `docs/tavla_sync.md` stays the contract
> for how a conversation reaches every device, and `docs/family_services.md` the
> fold's word on what a fact is; where this document and those disagree about a
> *mechanism*, they win. This one owns the shape of a conversation with people in
> it.

The one-sentence design: **a conversation is a room of members, the box is one of
them, and every member's device renders the same room — from facts every box in
the house already carries.**

## 0. The stances — decided

- **Household-visible facts; membership is the API's scope, not cryptography.** A
  room is private from *guests* and from non-members in the API and the views —
  not from a box the household owns. "Chat" implies a guarantee we are not
  making; cross-household chat needs per-conversation keys and is its own design
  (§10 defers it by name).
- **The box is a member, and speaks when addressed.** In a 1:1 it answers every
  message; in a room with people, **only when named** (`assistant.name`, never a
  knob key — the parse is `@lyra` today). A bot that replies to every human line
  is a firehose.
- **Authors are in the transcript and in the prompt.** `ViewMessage` grows
  `author` (the fact's author) and `name` (a display name), and the upstream
  prompt renders the same — the speaker prefixed onto the content in
  `inject_params`, because chat templates do not reliably honour OpenAI's `name`
  field. Without it a group is a wall of unattributed text, for the readers *and*
  the model.
- **Names, never knobs.** A conversation is titled by who is in it: a DM by the
  other person's name, the box's room by the assistant's name, a group by its
  `TitleSet` (or its members). The box's own `title` is the name you gave the
  chat, *else the first thing said* in it (`conversation::view::title`) — and
  **that derived half is her threads' alone**: a chat with another person reads
  who it is with, in the header exactly as in the drawer
  (`lib/rooms.js::chat_title`) — a pair above all, which can never be renamed,
  so its box title is never a name at all. **The assistant is called what the
  household named her** (`assistant.name`, falling back to the row the
  `thinking` binding asks) and **the model behind her** is named by that row
  (`view::model_name`) — never a URL, never a knob key.
- **A box 1:1 names itself, once.** A direct chat with the box — one member,
  `assistant` true, never a group and never a person's channel — is asked
  **once**, right after her first reply, for **one line**: `<emoji> <title>`.
  The answer is the conversation's own `title` — the string a `rename` writes,
  on the same `Op::TitleSet` register, so no new field and no new op — and the
  **web splices it** (`lib/face.js::split_face`): the leading emoji is the
  chat's face, the rest its name. The emoji stands in place of her generic mark
  in the drawer row and the chat header, and her lyre stays where it means *the
  words are the box's* (the message discs and the composer). A rename *with* an
  emoji in front is how a person changes the face, and a rename **without** one
  restores the default: the face simply *is* "the title's first grapheme, when
  that is an emoji". A refusal, an absent quick model, or an answer that does
  not parse keeps the derived title — recorded under `models::quick` where a
  dial happened (and said in the log everywhere else), never retried and never
  nagged, because the gate is her
  *first reply* and not the title being empty (`naming::first_exchange`). No
  name a person gave is ever overwritten: the birth title and a later rename
  both win, and the write re-reads the chat before it lands
  (`proxy::name_the_chat`).
- **Seen is a watermark of the member's, on the box; the display is local.** Read
  state cannot live in one device's cache: a phone that read fifty rooms and a
  laptop that wakes after a week must agree. The watermark is the member's own
  fact, replicated; only the dot's rendering is local.
- **A room is linear.** Messages append at the head; the box's answer never
  buries a person's message on a branch (§4).
- **A pair has one channel.** Two people have exactly one conversation, with the
  box in it or not: her place there is a flag on that channel (`assistant`), and
  never a reason for a second room. A group (two besides you, or more) is its
  own conversation, and the box's own threads are hers to have many of. A
  **direct channel is also never renamed**: it is called by the person it is
  with (`row_title`), so a name given to it would be read by nothing but its own
  header — and its people are not a list to edit either, for the same reason:
  the pair is keyed person-to-person (`lib/rooms.js::pair`), so its settings
  screen draws no list of them at all, and the one control on it is a checkmark
  reading *Lyra answers* (her name from `assistant.name`) — the single fact a
  pair can change. **A room starts without her too** (the owner's ruling,
  2026-09-28: *group chats shouldn't be created with Lyra already in them*):
  the picker carries `assistant: false`, and her place is asked afterwards,
  like a pair's — the same checkmark on the room's own settings screen
  (`ChatSettings.svelte`), standing as a setting of the room's and never as a
  row among its people. A group's name is the group's own, and is set on the
  group's own screen — the chat's settings (`ChatSettings.svelte`), never a
  drawer row.
  `web/apps/tavla/store/room.js::start_room` is where every device keeps the
  first half, `lib/rooms.js::renamable` (`!pair`) the second.

## 1. The vocabulary — what a room is

The room's vocabulary grows by two facts and a register, and the read's shape by
one more (`MessageDropped`, §2 — the shape a person's Delete left: a tail that
moves without re-minting a single key), with no change to what a message
already is (`docs/family_services.md`'s op table grows in the same commit as
the code).

| op | shape | who writes | fold |
|---|---|---|---|
| `MembersSet { conversation, user, members, assistant }` | the room's people, and whether the box is in it | any member | LWW under the canonical order |
| `Seen { conversation, user, node }` | the last node this member has seen | that member only | LWW; monotone in practice |
| `MessageDropped { conversation, user, node, parent, tail, head }` | the read's shape after a person takes a message out (§2) | its author (anyone, when nobody else is in the chat) | the tail re-hangs under `parent`, keeping its keys; `head` is where the read goes |
| *(existing)* `MessageAdded`, `HeadMoved`, `TitleSet`, `EffortSet`, `ConversationDeleted` | unchanged | | |

A **room today is the special case**: `members = [you]`, `assistant = true`.
Conversations created before this change are not read — the clean-install rule
(`docs/family_services.md`) offers no compat reader, and `.tmp/tavla` gets wiped
on the wave that lands the fold change.

**Placement.** `MessageAdded.user` stays the conversation's creator, and
materialization writes one markdown file **per member** per conversation —
`conversations/<member>/<id>.md` — so `load_conversation`, the per-user cache and
the export door are all unchanged. Five people in a room is five small files on
each box; heavier layouts are named, not built.

**The doors that must check membership** do, and answer a non-member the way they
answer a stranger: 404, never 403 — whether a room exists is the household's
business.

## 2. The doors

- **`POST /tavla/conversations/{id}/messages`** — a person's message:
  `{text, attachments, client_id}`. Saves, commits to the spine, pings
  **every** member's devices — the sender's own included, so their echo
  settles and the ghost dies — while the wake skips the sender and anyone
  already caught up (§6), touches no model. A message may be
  files and no words; one
  with neither is refused. The reply is the same receipt a detached send gets —
  `202 {conversation, seq}` — so a device's echo dies on the same rule whichever
  door it used. This is the door a room uses, and the one an offline device
  queues against. A `client_id` the box already saved for that conversation makes
  the whole thing a no-op. **A room's first line may carry the room itself**
  (§1/§9 step 4): `members`/`assistant` (the people a picker chose) and `title`
  (the picker's own field) — all three read only where the door *mints* the
  conversation, the title through `view::clean_title`, the same reading a rename
  gets. A name is not a room: a body that carries one and no people mints
  nothing (its 404 stands), and on a chat the box already holds all three are
  `PATCH`'s business.
- **`POST /tavla/v1/chat/completions`** — unchanged: the OpenAI-shaped door that
  saves a person's message *and* starts a turn. In a room a **mention** goes
  through it (or the message is sent plainly and the box notices the mention —
  §4). Plain OpenAI clients keep working exactly as today.
- **`POST /tavla/conversations/{id}/seen {node}`** — the watermark. Idempotent
  and monotone: a watermark at or before the held one is a no-op, and so is a
  node this room no longer reads. Answers `{conversation, seen}`. Pings **only
  the member's own devices** — the one ping that is not for the room — and
  carries the marker as its author, so the pusher leaves those devices alone
  too: a read state can only clear a dot, never make one.
- **`PATCH /tavla/conversations/{id}`** — `title`, `effort`, `drop`, and the
  room's own `members`/`assistant` (§1's `MembersSet`), as today,
  membership-checked; any member may rename, change the room's effort, its
  people (you always among them — a list without the sender is refused) or take
  the box out. It is the one door the chat's settings screen writes through
  (`ChatSettings.svelte`: the people, her place, the name). `drop`
  stays and is the author's: in a **room** a person may take only **their own**
  message out — another member's line, and the box's answers, are refused,
  because somebody else's words are not theirs to un-say — while a chat with
  nobody else in it is all the person's, the box's answers included. The
  dropped span — a person's own line with the answer it brought, or a whole
  answer run — leaves the read
  and **the messages after it keep the node keys they had**. A node key is what
  every device keys its log by, what a read mark names and what a notice's
  sentence derives from, so a tail that came back under fresh keys would
  re-mount every message after the dropped one on every device — a drop that
  reads as a re-send. The drop is therefore a fact about the shape, not a
  replay of words (`MessageDropped`: the dropped node, the parent the tail
  hangs under, the tail's keys, the head — `conversation/spine.rs`), and the
  nodes it takes out of the read stay in the log as the branch it left. `drop`
  is refused while a turn answers (§4); **edit and retry are assistant-room
  affordances** — forking a room for everyone is a shared history rewrite and
  stays out of v1.
- **`DELETE /tavla/conversations/{id}`** — the tombstone, by any member
  (`ConversationDeleted` already replicates the disappearance). **A file the
  box can no longer read is still its owner's to take away**: every other door
  reads the transcript first, so a leftover from before the writer signed a
  person's line was un-deletable exactly as it was unreadable. The read path is
  not bent for it — the door asks the membership wall and the reader's verdict
  apart (`conversation::holds_member`, `conversation::unreadable_copy`) — so a
  readable file, and a copy in a room the asker is not in, still answer the 404
  a stranger gets.
- **`GET /tavla/conversations/{id}/export`** — the markdown the box already
  renders, `Content-Disposition: attachment`. Membership-checked.
- **The roster the screens tick** — `GET /auth/fed`'s `people` block already carries every
  member, with their faces (`slepau/auth/src/ends/fed.rs`); a focused
  `GET /auth/people` is the tidy version if the fed view proves awkward. Avatars
  are `GET /auth/user/{user}/photo`. **Nothing new is stored** — the roster is
  auth's, always has been.
- **The transcript read** — `conversations/<id>` over `/tavla/stream` (the
  socket, §3) — is the one read that takes a **value**: `{"around": "<node
  key>", "limit": <n>}` opens the history around that key, `{"since": "<node
  key>", "limit": <n>}` answers only what is new past a read mark, and
  `{"limit": <n>}` with no `around` is the tail itself — the **newest `n`
  displayed messages** — instead of answering the whole path (§3, "A page at a
  time").

**Media in a room needs no new mechanism**: `media_get` already serves any
signed-in member any id (`is_guest` is the only gate). Guests still see nothing.

### Media in a message

A message's files are drawn as a **band**, not a list of names
(`web/apps/tavla/MediaBand.svelte`): one picture *is* the message (its own
aspect, fitted to the column, no filename), several collapse into one collage
— a wide tile on top, the rest under it, four at most and the fifth a `+N` on
the last tile — a video is its own `ss=1` still with a play mark, an audio is a
strip (player, name, length), and anything else is a card: kurji's file icon,
the name, and the facts the record answered with (size, a pdf's pages).

**The composer's tray is the media too** (`web/apps/tavla/FileChips.svelte`,
2026-11-03). It was a wrapped row of text pills — right-aligned, half the row
dead to their left, every pill spending its width on a filename (the owner:
*the names are taking up MORE space than the media itself, the media isn't
speaking*). It is now a strip of square tiles that owns the composer's width
from its left edge, and the tile **is** the file: a picture is its thumbnail, a
video its poster, a sound its waveform (`@stores/peaks` + `@comps/Waveform`, over
the audio family's hue), and anything else its family's glyph and hue
(`apps/kurji/file_icons.js`). **Nothing is drawn on top of a tile** (owner,
2026-11-02: *lets not have any kind of play button in the draft media section* …
*the videos still have them*): there is no play disc on a sound and no play mark
over a video's poster — one door per tile, and a thing is *played* in the stage
that door opens. The one control is the ✕, and only on an editable tray. The
name is demoted to an ellipsised whisper over the tile's foot, with the whole
name in the tile's `title`; `lib/attach.js::chip_label` is that whisper and
nothing else. **A tile is a door**: a tap opens the record in kurji's stage
over the chat (`lib/gallery.js`), with **the tray itself as the walk** — every
record it holds, in tray order and whatever its kind (2026-11-04, the owner's
second report: *if I click on images the viewer comes up but doesn't let me
scroll through the rest of the audio attachments*). A sound is a stop like any
other, drawn there as its ring; a document is its first page with the reader
behind a button; a file with no viewer of its own is its card. A chip still
going up has no record and is no stop. The strip's order **is** the attachment
order a send carries, so a drag (pointer or touch) or ←/→ on a focused tile
re-orders the tray itself and a draft stores that order like the rest of the
tray. A *chat* was never a tray.

**The tray is a strip of the things being sent, and it is handled as one**
(2026-11-04, the owner's reference being WhatsApp's attachment preview: *lets
take a bit of inspiration from whatsapp's design*). Three things were borrowed
and two refused. Borrowed: **the order is on the tile** — a small number in the
corner, the picker's numbered picks, read here as the send order a drag can
change (while a tile is held, the numbers read the order the strip *would*
have); **large round controls** with room around them — the ✕ is a `44px` box
(`lib/attach.js::TRAY_HIT`) standing off the tile's corner with a smaller disc
drawn inside, never a disc that is its own 1rem target; and **the one item being
worked on owns the surface** — the held tile leaves the flow, grows and casts
the row's only shadow, while everyone else closes around the gap. The tile grew
with them (`6.5rem` floor, three across a 390 px phone, six across the
composer's desk column) because a stamp is not something a finger moves. Refused:
the clip's full-screen single-preview and its editor toolbar — the composer is a
footer, the conversation stays on screen, and a picture's own deep screen is
kurji's stage, one tap from the tile.

**A tile wears no frame, and its two marks are its two corners** (2026-11-05: the
owner asked for *no borders around the items*, then for the ✕ to be *part of the
corner not a separate floating circle inside*, then for the sequence number to be
the same *… but ALSO part of the corner itself*). The hairline around every tile
went — a picture already has an edge, and hover, focus, a held tile and a failed
one answer with an outline instead. The ✕ is an ink ear cut from the tile's
top-left, its outer radius the tile's own, the mark in the point of it, over the
same 44 px target; the number is the mirror ear in the top-right in a fainter
ink with a smaller digit, because a reading is quieter than a control.

**The tray is one row that scrolls, never a grid** (2026-11-02, a phone holding
twenty-one files: the wrap made seven rows and pushed the conversation and the
input off the screen — the owner's *a very simple to catch bug … shameful
really*). Tiles grow into a row with room and never shrink out of one, and what
does not fit is a sideways scroll — so the tray is one tile tall whatever it
holds. Nothing is drawn over a tile: no play disc on a sound, no mark over a
video's poster, because a tile is one door and a thing is played in the stage
that door opens. The only control is the ✕, and only on the composer's tray —
which is the tile's own corner, not a disc floating in it (2026-11-05). The
keyboard is a hand too: ←/→ on a focused tile moves it, and the row scrolls the
least it can to show the tile it just moved (`reveal_scroll`, `TRAY_PEEK`).

**A drag begins only after the hand has moved** (`TRAY_GRAB`, 8 px): below that
a press is a tap, so the tile's door still works and a finger's own wobble is not
a re-order. The pointer is captured once the tile is up, and the tile's picture is
`draggable="false"` — **Gecko drags an `<img>` natively**, and that drag was what
silently ate every attempt to move a picture in Firefox (`dragstart`, then
`pointercancel`, and no pointer stream left for the tray).

**A drag and a sideways scroll share the row, and the row wins the sweep** (the
one-row strip broke the drag, 2026-11-05: *drag and drop now are compromised … do
it properly*). Three rules, because a strip is not a grid:

- **The boxes are read live.** A lifted tile is `position: fixed`, but the row
  under it scrolls, so the other tiles' boxes are asked for again on every move
  and every frame (`FileChips.svelte::boxes` → `drop_slot`) — a snapshot taken at
  `pointerdown` put the gap where the row *had been*, which by the end of a long
  drag is most of a strip away.
- **The row runs at its edges.** A hand inside `TRAY_EDGE` (64 px) of either end
  scrolls the strip itself, from nothing at the band's inner edge to
  `TRAY_SCROLL` (20 px a frame, ~1200 px/s) at the edge, ramped by the square of
  the depth (`autoscroll_dx`) so the row yields rather than lurches, and applied
  frame by frame against the frame's own `dt`. The gap is re-decided each frame
  as the tiles pass under the hand — which is how the first attachment is carried
  to the twenty-first, a place no hand can see.
- **A finger sweeps, a hold carries.** On a strip the two things a thumb does are
  both sideways, so the *hold* is the division (`TRAY_HOLD`, 300 ms): a sweep of a
  tile scrolls the row — in this component, 1:1 under the finger, with a fling
  (`fling_of`/`fling_next`) when it is let go — and a finger that holds a tile
  still has picked it up. `touch-action: pan-y` gives the horizontal axis to the
  tray and keeps the vertical one for the page, so a swipe up or down on a tile
  is still the chat's. A mouse needs neither: its press-and-move is the drag at 8
  px, and its scroll is the wheel. `pointerup`, `pointercancel` and the component
  going away all settle everything — the hold's timer, the capture, the frame
  loop — and a cancelled gesture commits no move.

**A draft outlives the chat it was typed in.** Leaving a conversation keeps the
composer's words and the files that landed, under that conversation's own id in
this device's storage (`web/apps/tavla/lib/draft.js` — device state, never
household state), and coming back to it puts them in the box again — in the
order they were left in, drag-re-ordered or not (`create_tray`'s list is the
order a send carries). A tray file is a
landed record's id, so nothing is uploaded a second time; a file that never
landed (`sending`, `error`) has no record to come back as and is not kept. A
chat with no id yet — a fresh one, before its first send mints it — has no key
and so no draft: nothing typed there can leak into the next chat.

**A picture's box is reserved from the last time its bytes landed.** A chat is
a column, and a picture that arrives into a 0 px tile drags everything under it
down as it loads — and again each time a view rebuilds those rows. Nothing the
box sends can say a picture's shape: the view (`slepau/tavla/src/types.rs`'s
`AttachmentView`) carries `{id, name, url}`, and no dimension is in it. So the
device keeps its own rough size per record — `naturalWidth`/`naturalHeight` off
the picture's `load`, under its own `localStorage` key beside the transcript
cache (`web/apps/tavla/lib/sizes.js`, `tavla:sizes`) — and writes it onto the
picture before the bytes are here: the tile of the one picture that is a message
(`web/apps/tavla/MediaBand.svelte`) and the pictures she wrote into her own
words (`web/apps/tavla/lib/inline_sizes.js`, the same walk as the charts) wear
the learned width and `aspect-ratio` until the real image lands, then the guess
is dropped. **The first open of a conversation still jumps**: the box has never
seen that record's bytes and can say nothing, so the cache only cures the opens
after the first — a dimension on the view is the first-open cure, and it is not
built here. The cache is never the truth: a wrong or missing entry costs a
jump, never a lie about the file.

**The kind is the record's, not the name's.** The tree keeps no mime
(`Attachment`'s own doc) and `AttachmentView` no longer guesses one: the web
asks the box that holds the file — one `HEAD /kurji/<id>?raw=true` per id,
cached for the session, so the type is the record's own (a gif stays a gif,
where the bare URL's default artifact is a still webp), the length is the
file's own, and no planner rung is queued. `raw` is also the animation door:
kurji's derived rasters are frame 0 of a multi-frame source, so a gif's moving
bytes only exist in the original, and that is what a message shows. A message
from before this — or a box that refuses — falls back to the extension reading
the tray's tiles carry (`lib/attach.js::tray_face`: the record's type first, the
uploader's name only where both are silent), and nothing else changed.

**The deep screen stays kurji's — and a message's media is one album, whatever
its kinds.** A tap on any picture in a message opens kurji's own lightbox over
the chat (`Details.svelte`, dialed lazily through `apps/kurji/stage.js`), with
**the message's own records, in the order it draws them**, as the walk list:
←/→ moves through the album you tapped in, the inspector and the download are
the room's, and the chat stays behind the frame. The three places a message
wears a picture are one behaviour, because the tap is the message's own
(`lib/open_pictures.js`) and the album is read off the DOM when the hand lands —
so a band that arrived a frame later, a block the letter reveal re-injected
(`AssistantMessage.svelte`) and a ledger unfolded by a tap need no wiring of
their own. `lib/media.js::record_id` is the rule for *which* records the walk
holds: the records kurji serves, so a chart the box rendered
(`/tavla/charts/…`) and a foreign hotlink are not in it. One store and one host
(`lib/gallery.js`, `Gallery.svelte`, mounted once by `App.svelte`) is the one
stage, however many places draw a picture: a tile of what was sent
(`MediaBand.svelte`), a picture she wrote into her own words —
`![creepy duck](/kurji/kohuf_…)`, which is what `gen_image` tells her to do, and
what she does — or a picture a call made, in the ledger (`Work.svelte`).

**A band's album is every record it draws, not only its pictures.** The band
declares it on its container (`data-album`, `lib/media_band.js::album_ids`): the
collage's pictures first — *all* of them, so the ones a `+N` hides are on the
walk, standing where the band stands — and then the rows under them, a sound's
strip and any card that is a record. So a message of two pictures, two sounds
and a pdf is one album of five in the order it reads: → from a picture lands on
the first sound in the viewer's **ring** pose, on again to the second, on to the
pdf (its first page, with `Open document` handing it to the browser's own
reader — `Media.svelte`), and back with ←. **A sound's strip is a door too**:
pressing it anywhere the transport is not (the pill's `@comps/SoundPill` puts a
transparent `door` under its controls) opens that same album at that record, and
the play button and the wave keep their own presses — a transport is a
transport. A card's link does the same. Both used to open a list of one, which
is the bug the owner reported (2026-11-03: *if I click on images the viewer
comes up but doesn't let me scroll through the rest of the audio attachments*).
**A referenced library video draws its first frame the same way**: `find_photos`
hands a video row the still kurji pre-warms (`?ss=1`, the embed's own poster
route — a bare `/kurji/<id>` is the mp4 an `<img>` cannot draw), so her
`![…](url)` draws a frame instead of the filename it drew before (the owner's
report, 2026-10-07), and the tap opens the same player.

**And no mark stands over a picture** (the owner's ruling, 2026-10-04: *each media
item doesn't have the cursor change — and they still show the corner download
icon; can they just behave like all the other media in a chat?*): a picture wears
a band tile's own pointer, and the corner download is gone — for every picture,
**the chart's included**: a chart *is* a record now (`gen_chart` keeps it in kurji
like a picture, `slepau/tavla/src/tools/kurji.rs`), so its download is the
record's own, in kurji's stage, and the export button that stood in for one
(`lib/export_images.js`) went with the last of the old route.

**And a picture the box drew knows its own date.** Nothing on kurji's date ladder
can find one for it — no camera wrote EXIF, and its name is a proquint — so the
viewer's clock could only say *no date* (the owner's report, 2026-10-04: *i opened
it in the viewer but it says that no date was set*). `gen_image` now hands the
moment in with the bytes (`X-Taken`, seconds since epoch, one reading for a
prompt's whole batch), and kurji stores it at the rung a typed date rides
(`db::taken::from_headers`, `Confidence::Told`). A browser never sends it: a
`File`'s `lastModified` is the copy's clock, which is the forged memory the
ladder refuses. The pictures ask
only pre-warmed rungs (the one picture the `1000` rung, collage tiles the
gallery's `500`, a video's still its `ss=1` key), so a message never queues a
cold build.

**And a picture the box drew is on its asker's wall, exactly as if they had
dropped it.** The call `keep` makes is the whole reason it can be: the asker's
own cookie, so the record is *theirs*; the name in the `Content-Disposition`, so
it is never the one shape a wall cannot draw (a nameless ingest, still crossing —
`docs/kurji.md`, "A record the box can't describe is not a member yet"); the
door's plain drop arrival, so it is on the counter; and `X-Taken` for its date,
so `newest` puts it where a person would look. Nothing about it is a second
shelf: `facts/mine` lists it, the room's own page holds it, and its tile asks
its rungs like any other — `slepau/kurji/src/ends.rs`'s
`a_picture_filed_for_a_member_is_on_that_members_wall` files the tool's own call,
header for header, and the pixels lane's `--flow kurji-arrival` lands one **the
same way** and asks the open room for the tile (`web/e2e/pixels/arrival.mjs`).
What the wall cannot do is hear about it on its own: freshness rides the box's
`media` ping alone (`docs/room.md` §2, one snapshot per session), so a room whose
socket missed the ping draws the picture on its next pull and not before.

## 3. The views

`conversations` (the sidebar) grew five fields and kept its shape — the row was
`{id, title, updated, created, effort, running}`:

```jsonc
{ id, title, named, pair, updated, created, effort, running, assistant,
  members, unread, seen, last: { author, name, preview, at, node } }
```

- `members` — who is in the room; the UI draws its faces from it (the header's
  line and a **drawer row's leading edge** both wear `FaceStack.svelte` — a group
  says all of its people, a room of one says its person — and the roster's discs
  stand on the settings screen's ticks and on each of a person's messages). **The
  header says who in faces only** (the owner's ruling, 2026-09-28: *faces YES,
  usernames no on that header*): the row beside the title is discs, and the names
  are the title's own business (`chat_title`, the people themselves where nobody
  named the room).
- `assistant` — whether the box is in the room (§1): the picker's other act, and
  what a device reads to know a mention here is addressed to nobody.
- `named` — whether `title` is a name the room was **given** (`Op::TitleSet`:
  the picker's field at the birth, a rename, or the one line a box 1:1 gave
  itself, §0) and not the box's own derivation from the first thing said
  (`view::title`). A header reads the name either way; a **drawer** needs them
  apart, because a room's row is who it is with unless it wears a name of its
  own (`row_title`). A **pair** is the exception either way: where the viewer is
  known its row title is the other person (`view::row_title`), whatever `named`
  says — a pair's stored name is read by nothing.
- `pair` — whether the room has **exactly one other person** (`view::Summary::pair`,
  the same read `row_title` names the row by). The app's own sentence reads it
  (`notify::chat_notice`): a pair's room is the person already said, so the
  sentence drops the room clause whole (`milo said something.`, where the web
  says `milo wrote.`). Never a redefinition of `named` — a pair's stored title
  is still a name there.
- `last` — the newest message's author and a short preview: the drawer's
  second line, and what a notification sentence is composed from *locally*
  (§6), so the carrier still learns nothing. Its `author` is also **who spoke
  last**, which the faces of a room lead with (`lib/rooms.js::spoken_last`,
  `FaceStack.svelte`: the drawer's row and the chat header both, animating the
  move when a message changes it — the box's own answers are the box's, and she
  is not a face in the room, so an answer leaves the order alone). Its `node` is
  the key that message was said at, and it rides the row for the one reader that
  cannot do without it: **a read marks a node and not a time** (§5,
  `conversation::spine::mark_seen`), so a phone's `Mark as read` action says this
  key back at `/seen` — the row's `at` would be a watermark that never moves
  (`docs/notifications.md`, "The record").
- `unread` — the member's own dot, derived from their `Seen` watermark (§5).
- `seen` — **the member's own read mark** on this box: the node their `Seen`
  watermark has reached (§5), or `null` when the box holds none. It is the same
  mark `unread` is derived from, and it is what a notification bubble asks its
  room past so it draws only what is new (`docs/notifications.md`, "The phone";
  `notify::tails`, the read's `since`).

The drawer is **one switcher over two partitions by who you are talking to**
(the owner's ruling, 2026-09-27; `web/apps/tavla/lib/rooms.js`). **People** is
the household's roster — **one row per person, always standing**, the channel
you have with them where there is one (named by the person, `row_title`, with
its last line and its stamp) and a fresh draft where there is not (a tap opens
or starts it; nothing is saved before the first send — a typed draft is this
device's own, kept under the chat's own id, so a chat with no id yet has none
to keep) — and the **group
chats** among them: **one list, newest first** (the owner's ask, 2026-09-28:
*order the chats on the pane by most recent at the top, same as conversations
with Lyra*; **on a phone the same list is drawn the other way up** — oldest
first, so the newest chat stands nearest the thumb, and the list opens at its
floor — the owner's ask, 2026-10-05: *I just don't want my finger to hurt every
time I want to open my most recent chat*; `lib/rooms.js::thumb_rows` turns the
chats over, her fresh-thread row keeping the floor and `New group chat` leaving
it for the head under the search (same day: *new group chat needs to move to the
top now, on touchscreens only, under search* — and only that one: *I said the
new group chat button NOT the new chat with Lyra button*), and `lib/pin.js`
places the
floor and lets go the moment a hand scrolls), people and rooms alike by the
stamp of their newest message
(`Summary.last.at`; a person you have never spoken to has none, so their row
stands under the chats in the roster's own order), a group named by its own
name where it wears one (`Summary::named`) and by its people where it does
not, and **`New group chat` at that list's foot** (`NEW_GROUP`, the owner's
words): a group is *started* by picking people — a different act from editing
one you are in — so the drawer has a small door of its own
(`NewGroup.svelte`: the roster's ticks and `Start`, and **not her** — she is
not picked here: her place is asked on the room's own settings screen, the
`Lyra answers` checkmark, and **a group is born without her** (`assistant:
false`, carried by the first send: two
people besides you or more, `lib/rooms.js::group_ready`, and nothing saved
until the first send carries the room). **A phone lifts that door out of the
foot** (`Sidebar.svelte`'s `.pinned` rules): it stands under the search there,
because it opens a *picker* and the foot is where the chats now end — a
picker is not a thing to hit while reaching for the newest chat. **The way out of that picker is the
door's own row**, standing at the same floor and reading
`lib/rooms.js::EXIT_GROUP`: the ✕
at the picker's top was a reach up the screen, and the row is where the thumb
already is. **Lyra** is the box's own threads
(`box_thread`), each reading **its own name** (`lyra_title`: the box's `title`,
which is the name you gave it or
the first thing said), never the repeated `Lyra` a whole tab of them would
read; her own fresh-thread row stands always at that tab's foot (`box_door` —
the box is a place to work, many threads, and each thread of hers is a row to
continue). **The partitions are absolute**: a thread of hers never stands
among people, and a person's or a group's row never stands among her threads.
The topic title is the chat header's (`current_title`, `lib/rooms.js::chat_title`)
and the export's — the box's own title only where a name can be one, and who
the chat is with anywhere else. Her tab's fresh-thread row says what the tap
does, not the name once more: `New thread with Lyra` (`lyra_rows`) — and the
two tabs' floor rows stand in one slot, one per tab, the lists scrolling above
them — on a phone the group door leaves that slot for the head, and hers keeps
it. The switcher is the drawer's head, **each destination's mark beside its
word on every device** (`Switcher.svelte`: the pointer decides where the line
stands, never what it says) — placed by **touch**: a
**phone** — a coarse pointer, whatever the width — opens on the **list**, and
there the `People | Lyra` line stands at the list's floor; a **desk** — a fine
pointer, at every width, a 600px window included — keeps the drawer as a
column beside the chat, with the line at its head. On a phone a tap on a row
**enters** the chat (the chat takes the screen, no panel over it) and the
header's back mark returns to the list — the browser's own back lands there
too, since a phone's screens are history entries; a desk's drawer is not
the history at all. **A picker is an entry of its own**, one over the chat it
was opened from: the attach surface and the emoji door close on the back
gesture and land on that chat — never on the list with the picker still up over
it, which is what a local `picker_open` cost (`lib/screens.js::panel_entry`,
`store/panels.js`). **A room you are in is edited on its own screen**: the chat
header's `⋯` menu holds `Settings` (first, ahead of the transcript's acts), and
that screen (`ChatSettings.svelte`, the third of `lib/screens.js`'s screens)
holds who is in the room (the membership `PATCH`), the box's place among them,
the name **only where a name is read** (`renamable`: a group, her own threads,
never a pair) and delete-for-everyone. It is a *screen*, not a panel: on a
phone it takes the pane whole, the chat stands under it, and the browser's own
back lands on the chat again; on a desk it is the pane, the drawer's column
beside it. The `+` that used to hang on the header's faces ("Who's in this
chat") is gone from every chat — in the box's own chat it never made sense,
and in any chat it was the indirection this screen replaces.

`conversations/<id>` is unchanged except that each message carries
`author`/`name`, and `pending` keeps its contract (`docs/tavla_sync.md`:
message-shaped, thinking included, never shown twice). A room nobody has said
anything in yet has `last: null`. `unread` comes off the log with `members`: a
box with no log answers a room it holds anything in as unread — the safe
direction, and no lie about what it cannot know.

**A page at a time.** A long chat is a page, opened around a key. The read
`conversations/<id>` takes an **optional value** — `{"around": "<node key>",
"limit": <n>}` (the node keys a search hit or a reply bar already carries) —
and answers the page of history holding that key instead of the whole path, so a
device opens the history around an address without the box shipping the whole
read. `messages` is that page: bounded by `limit` (absent reads a screenful;
a number below 1 reads as a page of one; a `limit` that is no whole number at
all makes the value unreadable, and so the whole view) and centred on the
anchor. `seq` stays the conversation's own fact count — a page does not
redefine it. Three
fields say where the page is: `before` is the displayed message just above the
page (`null` at the start) — the neighbour a client's day label, burst clock and
run-head test need, so a page's first message does not earn a boundary row it
did not earn — and `has_before`/`has_after` say whether the path continues past
the page. A page in the middle of
the history carries `pending: null` even while a turn runs — the turn's ~4/s
pings must not drag a reader parked in old history to the bottom — and `pending`
rides only a page that holds the tail (`has_after: false`), where it reads
exactly as the whole view's does — and a `limit` with no `around` is the tail
itself: `{"limit": <n>}` answers the **newest `n`** displayed messages, never a
centred page clamped at the end, with `has_after: false`, `has_before` saying
whether the read holds more above it, and the running turn's `pending`. **And
`{"since": "<node key>", "limit": <n>}` answers the newest `n` displayed
messages strictly after that read mark** (`Summary::seen`), the safe direction
of a mark the read no longer holds, and nothing before it — the read a
notification bubble fetches so it shows only what the member has not read
(`docs/notifications.md`, "The phone"). **A
value that is absent, empty or unreadable is today's whole view, unchanged**,
and a whole view carries `before: null`,
`has_before: false`, `has_after: false` — honest edges for a read that *is* the
whole history. **An `around` that names no message this read draws fails
loudly** (`No message <key> in this conversation`), never silently the tail: a
device that cannot get the page knows the address is dead (the reply bar that
sent it there already reads `gone`). And a room this member is not in — or an id
nobody has saved — answers the empty transcript whether or not `around` was
given: a window never asks whether a room exists.

**And the device pages by itself: no button is part of reading a log.** The log
draws a page, so a reader who keeps scrolling reaches an edge of what is drawn;
an edge is not a wall. Coming **within a screen** of either edge grows the page
one page further, in that direction, and the **row under the eye is held where it
stood** (`hold_place`/`resume_place` — `overflow-anchor: none` is deliberate, so
the device pays that itself): rows arrive above the reader without moving the
text they are reading, and the same going down. The decision is a pure rule
(`web/apps/tavla/lib/paging.js::seam`) handed the scroller's own numbers, and it
is taken from the scroll the reader made — never from a press.

**The tiers are the device's own copy first, the box second.** A page it has
already read is still here: `lib/messages.js`'s copy keeps every message it has
seen and the stretches of order the box vouched for, so growing a page onto
visited ground is an **address** changing (`around` re-slicing the copy), not a
read (`lib/paging.js::cached`, `store/views.js::grow_window`). Only a seam the
copy's own run does not reach is `around` asked of the box — which is what makes
a second walk over the same history instant, and why a fast scroll to the top and
back asks nothing the second time. While a page really is in flight the log says
*coming* with a hairline that breathes at its own edge — a shape, not a control,
and no height, so nothing moves when it goes.

**A "Newest messages" chip is a way back, never a way to load.** It is drawn only
while the page on screen does not hold the tail (a jump into history, a page still
on its way), and it stands at the pane's bottom edge **outside the scroller**, so
it is never drawn among the bubbles and never scrolls with them. The tail itself
arrives by scrolling: reaching the end of a page that holds the tail hands the log
back to the tail's own list (`close_window`), so following a turn resumes exactly
as a log that never left it. **A row drawn is always a real message** — a key with
no message kept under it is left out of the page, never drawn as a stub a hand
can hit.

**That promise needs the transcript to be the tail, not a page.** A page read for
the window rides the conversation's own resource, and the socket hands every
answer for a resource to its subscription (`web/common/stores/socket.ts`), so a page
arrives on the subscription's door too. It is weighed into the device's copy —
where a window draws from — and **never becomes the transcript**: an answer is
the conversation only when it holds the tail (`has_after: false`,
`lib/messages.js::holds_tail`, `store/views.js::on_view`). Otherwise the log's
"tail" would be whatever page it last asked for, and the close at the bottom
would draw history and throw the reader back up it — the walk down that could
never arrive (2026-11-02).

The prompt reads the same attribution: a person's message goes upstream with
their name prefixed onto its content (`Anna: …`), because everyone in a room
arrives as the `user` role; the box's own turns carry none, their role already
says who is speaking.

**And a picture rides it as jpeg or png, ever.** A llama.cpp image loader
decodes those two honestly and hallucinates over the rest — a WebP above all
is an answer about a picture it never decoded. `attachments.rs::for_model` is
the one rule: a record already jpeg or png goes as it is, anything else is
asked of kurji as a jpeg (`type=…&strict=1`), and bytes that still come back
in another type are named with their format rather than sent. lanli's
`look::readable` is the same rule, learned first.

**And the prompt knows when she is one of the people** (the owner's ask,
2026-10-04: *when she only participates in conversations, not to end things in a
follow-up — act more like just another person in the chat*). A conversation with
more than one person in it is a room, so `proxy.rs::room_voice` appends a section
that says so: she is one of the people there, she says her piece and stops, and
the closing offer — *want me to…?*, *let me know if…* — is named as the thing not
to do, because an offer is the assistant's tic and neither a question nor a
remark is. Her own chat keeps the assistant's voice: one person, and she is that
person's. It is appended like the house rules, so a prompt keeps its shape and
only gains a paragraph the day a second person joins the room.

**And it says nothing about silence.** There is no silent turn — an answer that
comes back with no words and no call is a *fault*, and the box names it on her
behalf (*The model didn't answer. Try again.*, `proxy.rs::run_loop`) — so the
section neither licenses it nor explains it away: it says the shape of her voice
and stops (the owner's ruling, 2026-10-04: *just remove that last line entirely,
no need to overspecify*).

**Search** is the one new read: an `Ask` on the socket — a value in (`q`) and a
value back (`[{id, title, snippet, at}]`, ~20 rows). Today a substring over the
member's own files under `conversations/<member>/`; indexed retrieval (lanli's
embedding space) is the seam it leaves open. **The field filters the list you
are in**: in People the rows are filtered by name locally
(`lib/rooms.js::people_matching` — the household is all here, nobody to ask),
in Lyra the box's own answers are narrowed to her threads (`lyra_hits`).

**A hit is a conversation, and the excerpt is where in it** (`view::Hit`,
`snippet` framed `SNIPPET_BEFORE`/`SNIPPET_AFTER` around the first matched word,
`at` the instant of the message it was cut from). The chrome's overlay draws
both — the excerpt as the row's context line with the matched word marked, and
`at` as the row's date (`lib/rows.js`, `lib/time.js::stamp`) — so a person can
tell *which part* of a chat matched before clicking. **What no hit carries is
the message's own node key**, so a row lands on the chat and not on the message;
the landing shape for a message already exists (`?c={id}&n={key}`, §6,
`lib/landing.js`), and `view::hit` already holds the matched node in hand — one
more field on `Hit` is the whole of the gap.

## 4. The box in the room

**One pen per conversation.** `Turns` is keyed by **conversation alone** — two
people in a room share one pen, and while the box is answering, a second mention
is saved and queued, never a 409 that loses a message. In a room the second ask
through the OpenAI door is **saved and answered with the receipt**; a plain 1:1
keeps today's 409 with nothing saved (`docs/tavla_sync.md`, Send).

**The pen covers the turn's last write.** It is given up only once the
finishing save is durable, so the edit doors (`PATCH`, a `drop` among them) are
refused for the turn's whole life. Were the pen free a hair earlier, a drop
would be read from a file the answer had not reached yet and then written over
by the turn's own save, under a newer `seq` every device must accept — the
dropped message flashing back. The turn's place in the view rides its pen:
`pending` until the save lands, which is why a fetch is never answered the state
before the turn (`docs/tavla_sync.md`, Views;
`sync_contract::a_drop_under_a_finishing_turn_is_refused_until_the_save_lands`).

**The plain message door is free.** A person's message is appended to the head
and saved at once, even mid-turn — and it shows at once: the view cuts at the
running turn's anchor only for the turn's own words, so the message the box
accepted is on every member's screen while the answer is still `pending`
(`sync_contract::a_rooms_message_lands_while_the_box_answers_and_is_never_hidden`).
The turn's own writes must never move the head
off a newer message: at `finish` (and at each tool-batch save) the box attaches
its answer to the **newest node the log holds**, not to its own anchor. The
anchor keeps its two jobs — what the prompt saw, and where watchers cut the view
while `pending` runs — and the head register always names the newest message.

**A drop moves the read; it does not replay the words** (`docs/tavla.md` §2's
`drop`). The span — a person's line and its answer, or an answer's run — comes
off the head path, the tail that followed it is re-hung under the node the span
began at, and the tail keeps every key it had. The log carries the shape as one
fact (`MessageDropped`), so the fold, the file and every replica read the same
room; a node key is an identity, minted once from `(parent, author, counter,
message)` and then kept — a replayed tail would re-mint it and every device
would re-mount the messages after the drop, which is exactly the re-send a drop
is meant to make false.

**A mention is never dropped.** When a turn finishes and the newest message is a
person's mention the answer does not cover, the box starts the next turn itself
(the same loop, spawned, no HTTP) — tool budget, TTL, Stop and the reaper all
still apply. The parse is the assistant's own name after an `@`
(`assistant.name`, never a knob key), case-insensitively and to a word boundary,
so `@lyraxyz` is somebody else's handle. The check is about messages **above the
anchor the prompt ended at**, so the box's own answer is never news to itself. The
chained turn runs as the member who spoke, with their name and nothing else of
theirs — no token, no caps, no per-person tool narrowing — because none of it is
in hand by then.

**The registers are the conversation's.** Head, title, effort and the room are
written under the conversation's **owner**, because the fold merges registers
last-writer-wins under `(counter, author, op_id)` and counters are per author:
written under whoever saved, the member who has said the most would out-vote every
later save. Messages keep their own authors; `Seen` stays the member's alone.

**The context is the room.** An addressed turn reads the whole head path — what
people said while the box was not addressed included — and the answer is authored
by the box. The context guard (§9 P5) counts the prompt, not the room: a chatty
week can hit the wall even though Lyra rarely speaks, which is why compaction is
the named deferral.

## 5. Unread, and the device that was away

**A watermark, not a cache.** A row is unread when the head path holds a message
**after** the member's `Seen` node whose **author is not you** (your own messages
never make a room unread, wherever they were typed), or when the watermark is no
longer on the head path at all (someone edited or dropped around it) — the safe
direction is always *more* unread, never less.

**Marking read is a scene, not a click.** The device advances the watermark when
the conversation is **mounted and the window is visible and focused** — the same
"in front" the notification budget uses, one notion for the whole app. It sends
the head node it rendered, debounced (~1 s), on open, on each new view while in
front, and on the way out. Hidden, backgrounded, or another island in front:
nothing is marked. A read you did not do is worse than a dot you did not clear.

**The device that was away — the fifty-chat case.** The dot is computed from the
*member's* watermark, never the device's cache, so a laptop that wakes after a
week of phone activity shows exactly what nobody has read: usually nothing,
occasionally the real thing. Were the watermark local, that laptop would show
fifty phantom unreads, and every fix for it would be a lie that hides real
messages. The one device-local thing left is the **bubble budget** (§6): a device
bubbles a room its row says is unread at a `Summary::updated` this device has not
announced — and the memory of what it announced is the row's own watermark, never
the cache. A live app's socket keeps its cache to the millisecond, so a row that
measured the rise against it would find its news already there and say nothing;
the process's knowledge and the member's are two different things. A device that
has never met a room bubbles it like any other: the fifty dots were never a storm
the member could not want, only the price of a lie (a room silent because another
device already knew it).

**Private by construction.** The watermark is written only by its member, read
only by their views, pinged only to their sockets. It is not a read receipt:
nobody else learns that you looked.

## 6. Notifications — a row for the chat table

`docs/notifications.md`'s projection contract grows one row:

| Row | The ping (emitter, audience) | The view | The diff | Clears by |
|---|---|---|---|---|
| A room turned unread | `conversations` / `conversations/<id>` — tavla, a **socket ping for every member** of the room (the writer's own devices and a caught-up member included, or a ghost never dies and a second tab never moves), and a **wake for the room but the write's author** and **but a member whose own seen already covers the newest word** — and **no wake at all while a turn is answering** | `conversations` (row `unread`, `updated`, `last`) | a room **unread at a `Summary::updated` this device has not announced** | saying it — one bubble per room under the room's own id, silent after the first; **reading it takes it down** everywhere |

- **Every member's device hears the ping; the wake is the smaller audience.**
  A ping is a refetch, and a view that is never pinged never settles: the
  writer's own tab would keep its ghost and a second tab of the same account
  would never see the message, so `slepau/tavla/src/socket.rs::ping_room` and
  `conversation::manager::save_conversation` name **every** member on the wire
  (`web/apps/tavla/lib/sync.js` is where the ghost dies). The push that follows
  is narrower (`common/src/push.rs::news`): **the write's author is removed
  first** — your own words make nothing unread (§5), and skipping it is what
  keeps the answer's own wake from being held behind the writer's — **and so is
  a member whose own seen already covers the newest word** (`view::due`, the
  complement `view::caught_up`, carried on the ping as
  `common::socket::ResourceMessage::caught_up`): their device still fetches and
  settles, but a wake for them could only say nothing. **And a turn in flight
  arms no wake at all**: each intermediate save — a tool call, a step's thinking
  — is socket-only (`conversation::save_conversation_quiet` marks the ping
  `wake: false`), so the phone is rung for the answer when it stands, never at
  each landing (`proxy::TurnState::save_step`).
- **The window is the reader's grace.** The seen mark is debounced about a
  second (`web/apps/tavla/lib/read.js::MARK_DELAY`) and the pusher dials five
  seconds after the write (`common/src/push.rs::DEBOUNCE_SECS`), so a member
  looking at the room when the message lands has marked it before the wake
  leaves and their phone is **never rung at all**. A read is itself a ring for
  the member's *other* devices (`ends.rs::post_seen` → `common::push::settle`),
  and a wake still waiting out its window for that room is cancelled rather than
  rung — no bubble ever appeared, so there is nothing to take down.
- **Composition is local, from `last`**: `Lyra finished in Groceries.` /
  `Anna wrote in the kitchen.` — and **one bubble per room**, under the room's
  own id (`talebox-chat-<room>`), so a second room's bubble never replaces the
  first and one room's can be taken down without the others. **A later message
  in the same unread spell updates the text silently**; the spell's first
  message is the one that buzzes (`notify::Item::alert`, `Notices.kt`), and
  reading the room ends the spell so the next message buzzes again. **A room
  that wears no name is not named**: `named` is false, so the box says only
  that somebody spoke, and the sentence says `milo said something.` and not
  `milo wrote in Hi there.` **And a pair's sentence names no room at all**:
  the row is the other person (`view::row_title`, `Summary::pair`), so
  `milo wrote in milo.` is nobody's — the room clause is dropped whole, and the
  bubble's own title still reads that person (`Notice::room`).
- **Reading takes the bubble down, everywhere**: the look answers both halves —
  the rooms risen and the announced rooms now read — and a read is withdrawn
  under the room's own id. A sleeping phone never looks, so the node rings the
  member's other devices when the read lands (`common::push::settle`).
- **In front is quiet**: the window visible and focused hushes the bubble — it
  still marks the stamp, so the same message is not said the moment they look
  away — while the room's dot is cleared by the seen mark §5 already writes
  while the room is mounted and in front. The two rules are different on
  purpose: a window is not a room, and the wake's audience turns on the mark
  (§5), not on which island is showing.
- **Nothing new is stored on the node.** The wake is still an empty POST; the
  row's memory is a device-local **watermark** — `chats:<room>:<updated>` in the
  same `notices.json` the other rows keep their told-set in — and the words come
  off a view the device fetches anyway. **That memory is the row's own and not
  the mirror's** — the mirror is the process's, and a live process walks it in
  milliseconds — and reading a room forgets every stamp for it, so the next
  message there is the first of a new spell.
- **A click opens the room** at the head — the shell's `talebox://open` path.
- **The web tab's half is built** (`lib/tab.js`) and its ask is deliberate and
  once (`@stores/alerts`, the switch on the account page): where the browser
  allows one, the person has asked and the tab is hidden, the tab bubbles the
  same sentence. The browser owns the permission, so the switch reads it and a
  denial is said; the ask waits for the tap and never runs on load. **A phone
  browser is not a target** — the dev lane is plain HTTP (no secure context) and
  Android Chrome's `Notification` throws outside a service worker — so the
  phone's voice is the app's, one more kind in `app/src-tauri/src/notify.rs`,
  and the tab's is a desktop browser's `new Notification` and nothing more.

## 7. What the room does not change

- **The sync contract** (`docs/tavla_sync.md`) — views replace wholesale, pings
  mean refetch, `pending` is message-shaped, the ghost dies by `seq`. A room is
  more authors, not more disciplines.
- **The pen and the failure table** — Stop, the grace, the reaper, the idle
  deadline, the SSE path for plain clients.
- **Effort, thinking, attachments, charts, claims** — per conversation, as today;
  `claims.rs` re-derives what a room's files reference, so a shared image stays
  alive whether the asker or Lyra put it there.
- **The files are still the fold's view** — nothing here makes the markdown a
  source of truth, and `materialize_all` still repairs them at boot.

## 8. The voice

The room's sentences are the tale's (`docs/tales/`, `first_boot.rs`), and the
notification's are the tersest form of them:

| When | The words |
|---|---|
| A room turned unread, one | `Lyra finished in Groceries.` · `Anna wrote in the kitchen.` · `milo said something.` (a pair — the row is the person — and any room with no name) |
| Many | `3 chats have new messages.` |
| You are at the wall (§9 P5) | `This chat is full (150k tokens). Start a new one, or drop older messages.` |
| A file the model cannot read | `I couldn't read that one — here's its name and where it lives.` |

No ids, no counts of bytes, no knob names, no URLs. The sentences above are
the conversation's or a refusal's, and they are all the app says: the drawer
and the composer are wordless — names, titles, last lines and dates are data
and stay, and state, feedback and acts are marks whose words live in a
`title` (`docs/ui/plan.md` §The chat's own silence).

## 9. The near-term set — agreed, lands first

Each phase paid alone; every one is **landed** (P9 as its one sentence).

| # | Phase | Seams | Gate |
|---|---|---|---|
| P1 | Small correctness — the charts door gets `auth_required`, tool results get a ~64 KiB cap, the pending-vs-saved node-key drift gets a test, `The model didn't answer. Try again?` loses the question tag | `serve.rs`, `ends.rs`, `engine/executor.rs`, `proxy.rs`, `turns.rs` | `agent test tavla`, `agent check` |
| P2 | Blind cells — a fresh agent under the blind rule (contract: `docs/tavla_sync.md`, `docs/promises.toml`, this doc, the fold's section of `docs/family_services.md`); findings recorded in `docs/matrix.md` | `slepau/talebox/tests/it/tavla_blind.rs` | cells green, or findings logged unfixed |
| P3 | Search — input at the top of the drawer, `+ New chat` under it; results replace the list while typing; the `search` `Ask` of §3 | `socket.rs`, `App.svelte`, `store.js` | `agent test tavla` + `search.test.js` |
| P4 | Export, identity, timestamps — one `⋯` in the chat header: *Download .md*, *Copy .md*; the header titles the room; per-burst **clock time** from the node's `at` — stated once per burst, standing **above the message that opens it** (`lib/runs.js::time_marks`; `lib/time.js::time_of`, the device's own hour cycle, never a day word; the day is said once, above each day's first message, with the log's sticky while a hand scrolls back — the owner's ruling 2026-09-28), with the absolute instant and the relative reading in the `title`; the acts live behind the hand, a gutter `⋯`/right-click/selection menu | `ends.rs`, `serve.rs`, `view.rs`, the web | `agent test tavla` |
| P5 | Context guard — capture `usage.prompt_tokens` from the upstream's final frame, estimate between turns, refuse past `assistant.context` (default 150k) with the §8 sentence. The backend's own window (`/props`) is a **named gap**; **compaction is deferred, named** | `proxy.rs`, `types.rs`, one knob row | `agent test tavla` |
| P6 | Documents — text PDFs via a new kurji converter (`pdftotext`-shaped), scanned ones as bounded page renders when the thinking row can look at a picture (`image>text`); per-page caps and `pages 1-8 of 40` in the prompt | `attachments.rs`, `kurji/db/task/convert.rs` | `agent test tavla`, `agent test kurji` |
| P7 | Notifications — §6: the row, `last`/`unread` in the view, the web's title/favicon/hidden-tab bubble, the app's kind and budget | `view.rs`, `socket.rs`, `notify.rs`, `store.js`, the doc | the budget's unit tests; `test app` prints the notice — **not run**: `app check` is green, the by-hand gate is §11 |
| P8 | Offline sends — the box dedupes a client-minted message id (`client_id`, recent ids per conversation, **in the box's memory**: a restart forgets them and the residue is one duplicate the room can see); the device queues the ghost and drains on reconnect | `ends.rs`/`proxy.rs`, `sync.js`, `store.js` | `agent test tavla` + a `sync.test.js` resend cell |
| P9 | The queue — deferred, as agreed. OpenAI exposes no waiting state; the honest version is ours (`waiting` on `pending` behind a real concurrency gate) and waits for that gate. Until then, one truthful sentence when a queued turn dies at the idle deadline | one string | — |

**The generalization, in build order** (steps 1–5 landed; 6 is this line):
1. **The verbs** — `MembersSet` + `Seen` in `spine.rs`, the fold, `materialize`
   (per member), and the vocabulary's four tests (two boxes converge on
   membership; a watermark never unreads; a non-member's doors 404; a room's head
   is the newest message).
2. **The doors** — `/conversations/{id}/messages`, `/seen`, `/export`, the
   membership checks, `Turns` keyed by conversation, the mention parse and the
   chain rule (§4).
3. **The views** — `members`/`last`/`unread`, `author`/`name` on messages, and the
   prompt's speaker prefixes.
4. **The web** — the drawer's list (**one switcher over two partitions by who
   you are talking to**: People, one row per person always standing — the
   channel you have with them, or a fresh row where there is none — the group
   chats among them, **every chat by its newest message**, and Lyra,
   her own threads, each reading its own name; `+ New group` and the dim door
   went with it), the **chat's own settings screen** (the name first where a name
   is read, who is in the room, and at the body's foot her place — the
   `Lyra answers` checkmark — with the effort (`Thinking`) beside it, shown
   after it is ticked; delete-for-everyone —
   `Settings` first in the chat header's `⋯` menu; the `+` that used to hang on
   the header's faces is gone) and the drawer's **`New group chat`** row
   (the list's foot on a desk, under the search on a phone — §3; a group is
   started by picking people; the picker is headed `Select members`,
   its confirm wears the door's own name, and its one field is the room's own
   name — read where the box mints the room, `ends::born_title`, so no second
   request renames anything; the group is born **without** the box in it,
   `assistant: false`, and her place is asked afterwards on the room's settings
   screen, the checkmark), the faces beside the title, her dim lyre in the
   header's right cluster, the room's composer
   (plain door vs the OpenAI door), edit/retry hidden in rooms.
5. **Notifications and unread in the UI** — §6 plus the dot and its "in front"
   rule.
6. **Docs close** — this status line, `docs/family_services.md`'s tavla
   vocabulary, `docs/notifications.md`'s row, `atlas render`.

## 10. Deferred, named

Cross-household chat (per-conversation keys, a handshake, a threat model);
typing, presence and read receipts as a social feature; reactions, threads,
replies; **compaction** (P5 is a wall, not a memory — the next real design);
**the queue** (P9, waiting for a concurrency gate); voice (the `hear` binding is the door, and the librarian listens through it);
retention —
nothing in the house expires on its own, a room's facts are forever until the
tombstone.

## 11. The ritual — acceptance, by hand

The sync contract's list (`docs/tavla_sync.md`) still holds, and the room adds:

- [ ] Anna and John in one room on two boxes; a message from either lands on
      both, in order, attributed
- [ ] Lyra named mid-conversation answers; named twice while busy, twice
      afterwards, nothing lost; unnamed messages get no answer
- [ ] Anna's message typed while Lyra is answering appears **before** the answer,
      on every box — no branch, no vanished line
- [ ] read on the phone, the laptop (woken from sleep) shows no dot; unread
      everywhere it truly is
- [ ] a phone that was off for a day bubbles **once per unread room** — one
      alert each — and a room that keeps receiving updates while unread keeps
      the same bubble, silently re-texted
- [ ] a fresh install shows dots **and** bubbles the rooms it finds unread, one
      bubble per room and one buzz each; reading one on any device takes that
      bubble down on every device
- [ ] a non-member (a guest, an unlisted account) gets a 404 from every door
- [ ] the export downloads what the transcript shows
- [ ] a document attached in a room: the model reads what it can, names what it
      cannot

## 12. Honest residue

- **The household's boxes can read the house's chat.** Stated, not fixed.
- **A watermark can lag** a second behind the eye (the debounce): the dot may
  show for a beat after you look; it never hides a message.
- **A room's file is written once per member**, so five members is five writes on
  every box — fine at household scale, named in §1.
- **The assistant's context is the room**, so a chatty week costs prompt length
  even if Lyra rarely speaks — the wall (§9 P5) makes that visible, and compaction
  is the fix. **The wall's number is the box's own estimate** (P5): the backend is
  never asked which window it really has, because no verified `/props` shape lives
  in the repo; every finished turn logs the model's `usage.prompt_tokens` beside
  the estimate, so a keeper can see the drift.
- **A drop that would empty the view is a silent no-op today.** The P2 blind hunt
  found it (`docs/matrix.md`, the 2026-09-16 entry): the door answers `200`, saves
  and pings, the head is cleared, and the view falls back to the newest leaf — so
  the message the person removed is back. The *call* — should dropping the only
  turn empty the chat, take the chat with it, or refuse with a sentence? — is still
  to be made; the cell waits `#[ignore]`d, named, until it is.
- **A plain OpenAI client's unaddressed line in a room still starts a turn.** The
  OpenAI door is compat and unchanged; §0's "answers only when named" is kept by
  the room's own composer, not by the door. A household's devices obey it; a curl
  does not.
- **A chained turn runs without the mentioner's token.** The mention is answered by
  the same loop, spawned at the finish with the member's name and nothing else of
  theirs, so a tool that acts for a person finds no credential for that turn.
- **The owed queue is in memory** (the web's): a page reload drops what was
  waiting, and a box restarted between a save and its retry forgets the
  `client_id` (`once.rs`) — one duplicate either way, visible and deletable.
- **A phone woken cold hears rooms, at the cost of one more dial.** The
  doorbell and the desktop carry the tavla wire; `Shell::start_alone` now
  carries it too (`core::ALONE_STREAMS`), waits for it to answer within the
  wake's own patience, and drops it with the rest — still no socket held. A
  wire that never answered leaves the chat row for the next open, as before
  (`docs/notifications.md`'s residue).
