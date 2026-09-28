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
  so its box title is never a name at all. A model is named by
  `models.big_name` (falling back to `assistant.name`) — never the knob, never
  a URL.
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
  header. A group's name is the group's own, and is set on the group's own
  screen — the chat's settings (`ChatSettings.svelte`), never a drawer row.
  `web/apps/tavla/store/room.js::start_room` is where every device keeps the
  first half, `lib/rooms.js::renamable` the second.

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
| `MessageDropped { conversation, user, node, parent, tail, head }` | the read's shape after a person takes a message out (§2) | any member | the tail re-hangs under `parent`, keeping its keys; `head` is where the read goes |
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
  `{text, attachments, client_id}`. Saves, commits to the spine, pings the
  members' devices, touches no model. A message may be files and no words; one
  with neither is refused. The reply is the same receipt a detached send gets —
  `202 {conversation, seq}` — so a device's echo dies on the same rule whichever
  door it used. This is the door a room uses, and the one an offline device
  queues against. A `client_id` the box already saved for that conversation makes
  the whole thing a no-op.
- **`POST /tavla/v1/chat/completions`** — unchanged: the OpenAI-shaped door that
  saves a person's message *and* starts a turn. In a room a **mention** goes
  through it (or the message is sent plainly and the box notices the mention —
  §4). Plain OpenAI clients keep working exactly as today.
- **`POST /tavla/conversations/{id}/seen {node}`** — the watermark. Idempotent
  and monotone: a watermark at or before the held one is a no-op, and so is a
  node this room no longer reads. Answers `{conversation, seen}`. Pings **only
  the member's own devices** — the one ping that is not for the room.
- **`PATCH /tavla/conversations/{id}`** — `title`, `effort`, `drop`, and the
  room's own `members`/`assistant` (§1's `MembersSet`), as today,
  membership-checked; any member may rename, change the room's effort, its
  people (you always among them — a list without the sender is refused) or take
  the box out. It is the one door the chat's settings screen writes through
  (`ChatSettings.svelte`: the people, her place, the name). `drop`
  stays (a person may take their own message out): the dropped span — a person's
  own line with the answer it brought, or a whole answer run — leaves the read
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
  (`ConversationDeleted` already replicates the disappearance).
- **`GET /tavla/conversations/{id}/export`** — the markdown the box already
  renders, `Content-Disposition: attachment`. Membership-checked.
- **The roster the screens tick** — `GET /auth/fed`'s `people` block already carries every
  member, with their faces (`slepau/auth/src/ends/fed.rs`); a focused
  `GET /auth/people` is the tidy version if the fed view proves awkward. Avatars
  are `GET /auth/user/{user}/photo`. **Nothing new is stored** — the roster is
  auth's, always has been.

**Media in a room needs no new mechanism**: `media_get` already serves any
signed-in member any id (`is_guest` is the only gate). Guests still see nothing.

### Media in a message

A message's files are drawn as a **band**, not a list of names
(`web/apps/tavla/MediaBand.svelte`): one picture *is* the message (its own
aspect, fitted to the column, no filename), several collapse into one collage
— a wide tile on top, the rest under it, four at most and the fifth a `+N` on
the last tile — a video is its own `ss=1` still with a play mark, an audio is a
strip (player, name, length), and anything else is a card: kurji's file icon,
the name, and the facts the record answered with (size, a pdf's pages). The
composer's tray keeps the chip shape (`FileChips.svelte`); a *chat* was never
a tray.

**The kind is the record's, not the name's.** The tree keeps no mime
(`Attachment`'s own doc) and `AttachmentView` no longer guesses one: the web
asks the box that holds the file — one `HEAD /kurji/<id>?raw=true` per id,
cached for the session, so the type is the record's own (a gif stays a gif,
where the bare URL's default artifact is a still webp), the length is the
file's own, and no planner rung is queued. `raw` is also the animation door:
kurji's derived rasters are frame 0 of a multi-frame source, so a gif's moving
bytes only exist in the original, and that is what a message shows. A message
from before this — or a box that refuses — falls back to the extension reading
the chips always had, and nothing else changed.

**The deep screen stays kurji's.** A tap on a picture or a video opens
kurji's own lightbox over the chat (`Details.svelte`, dialed lazily through
`apps/kurji/stage.js`), with the message's own media as the walk list: ←/→
moves through the album you tapped in, the inspector and the download are the
room's, and the chat stays behind the frame. A card is a plain link to the
record — a pdf's reader is the browser. The pictures ask only pre-warmed rungs
(the one picture the `1000` rung, collage tiles the gallery's `500`, a video's
still its `ss=1` key), so a message never queues a cold build.

## 3. The views

`conversations` (the sidebar) grew three fields and kept its shape — the row was
`{id, title, updated, created, effort, running}`:

```jsonc
{ id, title, updated, created, effort, running, assistant,
  members, unread, last: { author, name, preview, at } }
```

- `members` — who is in the room; the UI draws avatars/chips from it.
- `last` — the newest message's author and a short preview: the drawer's
  second line, and what a notification sentence is composed from *locally*
  (§6), so the carrier still learns nothing.
- `unread` — the member's own dot, derived from their `Seen` watermark (§5).

The drawer is **one switcher over two partitions by who you are talking to**
(the owner's ruling, 2026-09-27; `web/apps/tavla/lib/rooms.js`). **People** is
the household's roster — **one row per person, always standing**, the channel
you have with them where there is one (named by the person, `row_title`, with
its last line and its stamp) and a fresh draft where there is not (a tap opens
or starts it; nothing is saved before the first send) — with the **group
chats** riding under them in the drawer's own order, a group named by its
people, and **`New group chat` at that list's foot** (`NEW_GROUP`, the owner's
words): a group is *started* by picking people — a different act from editing
one you are in — so the drawer has a small door of its own
(`NewGroup.svelte`: the roster's ticks, her one tick, `Start`; two people
besides you or more, `lib/rooms.js::group_ready`, and nothing saved until the
first send carries the room). **Lyra** is the box's own threads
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
them. The switcher is the drawer's head, placed by **touch** (`Switcher.svelte`): a
**phone** — a coarse pointer, whatever the width — opens on the **list**, and
there the `People | Lyra` line stands at the list's floor; a **desk** — a fine
pointer, at every width, a 600px window included — keeps the drawer as a
column beside the chat, with the line at its head. On a phone a tap on a row
**enters** the chat (the chat takes the screen, no panel over it) and the
header's back mark returns to the list — the browser's own back lands there
too, since a phone's screens are history entries; a desk's drawer is not
the history at all. **A room you are in is edited on its own screen**: the chat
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

The prompt reads the same attribution: a person's message goes upstream with
their name prefixed onto its content (`Anna: …`), because everyone in a room
arrives as the `user` role; the box's own turns carry none, their role already
says who is speaking.

**Search** is the one new read: an `Ask` on the socket — a value in (`q`) and a
value back (`[{id, title, snippet, at}]`, ~20 rows). Today a substring over the
member's own files under `conversations/<member>/`; indexed retrieval (lanli's
embedding space) is the seam it leaves open. **The field filters the list you
are in**: in People the rows are filtered by name locally
(`lib/rooms.js::people_matching` — the household is all here, nobody to ask),
in Lyra the box's own answers are narrowed to her threads (`lyra_hits`).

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
only bubbles a room **it already knew** — no cache entry, no bubble.

**Private by construction.** The watermark is written only by its member, read
only by their views, pinged only to their sockets. It is not a read receipt:
nobody else learns that you looked.

## 6. Notifications — a row for the chat table

`docs/notifications.md`'s projection contract grows one row:

| Row | The ping (emitter, audience) | The view | The diff | Clears by |
|---|---|---|---|---|
| A room turned unread | `conversations` / `conversations/<id>` — tavla, **every member** of the room | `conversations` (row `unread`, `last`) | a room this device already knew, now unread, not in front | reading it — self-clears with the watermark |

- **Composition is local, from `last`**: `Lyra finished in Groceries.` /
  `Anna wrote in the kitchen.` Coalesced to **one bubble per kind** (`3 chats
  have new messages.`), one stable notification id so a second replaces the
  first — the budget `docs/notifications.md` already specifies.
- **In front is quiet *and* read**: the same rule advances the watermark, so a
  bubble and a dot can never disagree.
- **Nothing new is stored.** The wake is still an empty POST; the told-set stays
  device-local; the words come off a view the device fetches anyway.
- **A click opens the room** at the head — the shell's `talebox://open` path.
- The web tab's half (title, favicon dot, hidden-tab Web Notification) is the
  cheap follow-up `docs/notifications.md` already names; the app's half is one
  more kind in `app/src-tauri/src/notify.rs`.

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
| A room turned unread, one | `Lyra finished in Groceries.` · `Anna wrote in the kitchen.` |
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
| P4 | Export, identity, timestamps — one `⋯` in the chat header: *Download .md*, *Copy .md*; the header titles the room; per-message **clock time** from the node's `at`, **inside the message** (`lib/time.js::time_of` — the device's own hour cycle, never a day word; the day is said once, above each day's first message, with the log's sticky while a hand scrolls back — the owner's ruling 2026-09-28), with the absolute instant and the relative reading in the `title`; the acts live behind the hand, a gutter `⋯`/right-click/selection menu | `ends.rs`, `serve.rs`, `view.rs`, the web | `agent test tavla` |
| P5 | Context guard — capture `usage.prompt_tokens` from the upstream's final frame, estimate between turns, refuse past `assistant.context` (default 150k) with the §8 sentence. The backend's own window (`/props`) is a **named gap**; **compaction is deferred, named** | `proxy.rs`, `types.rs`, one knob row | `agent test tavla` |
| P6 | Documents — text PDFs via a new kurji converter (`pdftotext`-shaped), scanned ones as bounded page renders when `models.vision` is on; per-page caps and `pages 1-8 of 40` in the prompt | `attachments.rs`, `kurji/db/task/convert.rs` | `agent test tavla`, `agent test kurji` |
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
   channel you have with them, or a fresh row where there is none — and Lyra,
   her own threads, each reading its own name; `+ New group` and the dim door
   went with it), the **chat's own settings screen** (who is in the room, her
   place among them, the name where a name is read, delete-for-everyone —
   `Settings` first in the chat header's `⋯` menu; the `+` that used to hang on
   the header's faces is gone) and the drawer's **`New group chat`** floor row
   (a group is started by picking people), the member chips, the room's composer
   (plain door vs the OpenAI door), edit/retry hidden in rooms.
5. **Notifications and unread in the UI** — §6 plus the dot and its "in front"
   rule.
6. **Docs close** — this status line, `docs/family_services.md`'s tavla
   vocabulary, `docs/notifications.md`'s row, `atlas render`.

## 10. Deferred, named

Cross-household chat (per-conversation keys, a handshake, a threat model);
typing, presence and read receipts as a social feature; reactions, threads,
replies; **compaction** (P5 is a wall, not a memory — the next real design);
**the queue** (P9, waiting for a concurrency gate); voice
(`models.transcriber` is lanli's door today); retention — nothing in the house
expires on its own, a room's facts are forever until the tombstone.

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
- [ ] a phone that was off for a day bubbles once, not per room
- [ ] a fresh install shows dots, never a bubble storm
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
- **A phone woken cold hears no rooms.** The doorbell and the desktop carry the
  tavla wire; `Shell::start_alone` carries only the primary, so a phone that
  started with nothing warm begins without the chat row
  (`docs/notifications.md`'s residue).
