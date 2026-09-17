# tavla — the house's chat

> **Status: decided 2026-09-16; built.** P1–P9 of §9 landed 2026-09-16–17,
> and the generalization with them: the verbs (`MembersSet`, `Seen`), the doors
> (`/messages`, `/seen`, membership, one pen per room, the mention chain), the
> views (`members`/`last`/`unread`, `author`/`name`, the prompt's speakers),
> the web's rooms (the picker, the chips, the composer's door rule) and the
> notifications. §11's ritual is the by-hand gate that has not been run; §12
> keeps what is honestly left. `docs/tavla_sync.md` stays the
> contract for how a conversation reaches every device ("one truth, dumb
> devices") and `docs/family_services.md` ("tavla — the transcripts") the
> fold's word on what a fact is; where this document and those disagree about
> a *mechanism*, they win. This one owns the shape of a conversation with
> people in it, and the phases that get there without waiting for the whole
> of it. Every stance in §0 is ratified; the near-term list (§9) is agreed
> and lands first.

The one-sentence design: **a conversation is a room of members, the box is
one of them, and every member's device renders the same room — from facts
every box in the house already carries.**

---

## 0. The stances — decided

- **Household-visible facts; membership is the API's scope, not cryptography.**
  Tavla's facts replicate to every box (`docs/family.md`, the `tavla`
  dataset), so a room is private from *guests* and from anyone who is not a
  member **in the API and the views** — it is not private from a box the
  household owns. Saying this out loud is the point: "chat" implies a
  guarantee we are not making, and the honest limit belongs in the document,
  not in a surprise. Cross-household chat needs per-conversation keys and is
  its own design; §10 defers it by name.
- **The box is a member, and speaks when addressed.** In a 1:1 with the
  assistant it answers every message, as today. In a room with people it
  answers **only when named** (`assistant.name`, never a knob key — the
  mention parse is `@lyra` today). A bot that replies to every human line is
  not a chat, it is a firehose.
- **Authors are in the transcript and in the prompt.** A message says who
  said it: `ViewMessage` grows `author` (the fact's author) and `name` (a
  display name — a username, or the assistant's name), and the upstream
  prompt renders the same (the speaker prefixed onto the content in
  `inject_params`, because chat templates do not reliably honour OpenAI's
  `name` field). Without this a group is a wall of unattributed text — for
  the people reading it *and* for the model.
- **Names, never knobs.** A conversation is titled by who is in it: a DM by
  the other person's name, the box's room by the assistant's name, a group
  by its `TitleSet` (or its members). Where a model is named, it is
  `models.big_name` (falling back to `assistant.name`) — never `models.big`,
  never a URL.
- **Seen is a watermark of the member's, on the box; the display is local.**
  Read state cannot live in one device's cache: a phone that read fifty
  rooms and a laptop that wakes after a week must agree (this is the
  correction §5 makes to "unread is client-local"). The watermark is the
  member's own fact, replicated like everything else; only the dot's
  rendering is local.
- **A room is linear.** Messages append at the head. The box's answer never
  buries a person's message on a branch (§4).

---

## 1. The vocabulary — what a room is

Two new facts, one new register, and no change to what a message already is
(`docs/family_services.md`'s op table grows in the same commit as the code):

| op | shape | who writes | fold |
|---|---|---|---|
| `MembersSet { conversation, user, members, assistant }` | the room's people, and whether the box is in it | any member | LWW under the canonical order |
| `Seen { conversation, user, node }` | the last node this member has seen | that member only | LWW; monotone in practice |
| *(existing)* `MessageAdded`, `HeadMoved`, `TitleSet`, `EffortSet`, `ConversationDeleted` | unchanged | | |

A **room today is the special case**: `members = [you]`, `assistant = true`.
Conversations created before this change are not read — the clean-install
rule (`docs/family_services.md`) offers no compat reader, and `.tmp/tavla`
gets wiped on the wave that lands the fold change.

**Placement.** `MessageAdded.user` stays the conversation's creator, and
materialization writes one markdown file **per member** per conversation —
`conversations/<member>/<id>.md` — so `load_conversation`, the per-user
cache and the export door are all unchanged. Five people in a room is five
small files on each box; heavier layouts (one file per conversation with
membership-scoped readers) are named, not built.

**The doors that must check membership** do, and answer a non-member the way
they answer a stranger: 404, never 403 — whether a room exists is the
household's business (`kurji`'s media_get already keeps that line).

---

## 2. The doors

- **`POST /tavla/conversations/{id}/messages`** — a person's message:
  `{text, attachments, client_id}`. Saves, commits to the spine, pings the
  members' devices, touches no model. A message may be files and no words;
  one with neither is refused. The reply is the same receipt the OpenAI
  door answers a detached send with — `202 {conversation, seq}` — so a
  device's echo dies on the same rule whichever door it used. This is the
  door a room uses, and the one an offline device queues against. A
  `client_id` the box has already saved for that conversation makes the
  whole thing a no-op: the message is in the room, so the retry only hears
  the receipt again.
- **`POST /tavla/v1/chat/completions`** — unchanged: the OpenAI-shaped door
  that saves a person's message *and* starts a turn. In a room it is what
  **a mention** goes through (the device may use it for the message itself,
  or send the message plainly and let the box notice the mention — §4 says
  which). Plain OpenAI clients keep working exactly as they do today.
- **`POST /tavla/conversations/{id}/seen {node}`** — the watermark. Idempotent
  and monotone: a watermark at or before the held one is a no-op, and so is a
  node this room no longer reads. The answer names the mark it holds
  (`{conversation, seen}`). Pings **only the member's own devices** — a read
  state is nobody else's business, so it is the one ping that is not for the
  room.
- **`PATCH /tavla/conversations/{id}`** — `title`, `effort`, `drop`, as
  today, membership-checked. Any member may rename or change the room's
  effort. `drop` stays (a person may take their own message out); **edit and
  retry are assistant-room affordances** — forking a room for everyone is not
  a message, it is a shared history rewrite, and it stays out of v1.
- **`DELETE /tavla/conversations/{id}`** — the tombstone, by any member
  (`ConversationDeleted` already replicates the disappearance).
- **`GET /tavla/conversations/{id}/export`** — the markdown the box already
  renders, `Content-Disposition: attachment`. Membership-checked.
- **The picker's roster** — `GET /auth/fed`'s `people` block already carries
  every member, with their faces (`slepau/auth/src/ends/fed.rs`); a focused
  `GET /auth/people` is the tidy version if the fed view proves awkward.
  Avatars are `GET /auth/user/{user}/photo`. **Nothing new is stored** —
  the roster is auth's, always has been.

**Media in a room needs no new mechanism**: `media_get` already serves any
signed-in member any id (`is_guest` is the only gate), so a picture Anna
attaches or Lyra draws is visible to the whole room today. Guests still see
nothing — that is the same line as everywhere else.

---

## 3. The views

`conversations` (the sidebar) grows three fields and keeps its shape —
today's row is `{id, title, updated, created, effort, running}`:

```jsonc
{ id, title, updated, created, effort, running,
  members, unread, last: { author, name, preview, at } }
```

- `members` — who is in the room; the UI draws avatars/chips from it.
- `last` — the newest message's author and a short preview. The sidebar
  wants it anyway (every chat app has it), and it is what a notification
  sentence is composed from *locally* (§6) — the carrier still learns
  nothing.
- `unread` — the member's own dot, derived from their `Seen` watermark (§5).

`conversations/<id>` is unchanged except that each message carries
`author`/`name`, and `pending` keeps its contract (§`docs/tavla_sync.md`:
message-shaped, thinking included, never shown twice).

A room nobody has said anything in yet has `last: null` — there is no newest
message to name. `unread` is the member's own and comes off the log with
`members`: a box with no log has no watermark to read, and answers a room it
holds anything in as unread, which is the safe direction and no lie about
what it cannot know.

The prompt reads the same attribution: a person's message goes upstream with
their name prefixed onto its content (`Anna: …`), because everyone in a room
arrives as the `user` role and a chat template's `name` field is not to be
trusted. One spelling, in a one-to-one as in a group — so growing a room
never changes the shape of a prompt the box has cached — and the box's own
turns carry none: their role already says who is speaking.

**Search** is the one new read: an `Ask` on the socket — a value in (`q`) and
a value back (`[{id, title, snippet, at}]`, ~20 rows). Today it is a
substring over the member's own files under `conversations/<member>/`;
indexed retrieval (lanli's embedding space, `docs/anchor.md`'s "tavla
retrieval") is the seam it leaves open.

---

## 4. The box in the room

**One pen per conversation.** `Turns` is keyed by `(user, conversation)`
today; it becomes keyed by **conversation alone** — two people in a room share
one pen, and while the box is answering, a second mention is saved and
queued, never a 409 that loses a message. In a room the second ask through
the OpenAI door is therefore **saved and answered with the receipt**
(`202 {conversation, seq}`, the same shape a detached send gets); a plain
one-to-one keeps today's 409 with nothing saved
(`docs/tavla_sync.md`, Send).

**The plain message door is free.** A person's message is appended to the
head and saved at once, even mid-turn. The turn's own writes must never move
the head off a newer message: at `finish` (and at each tool-batch save) the
box attaches its answer to the **newest node the log holds**, not to its own
anchor. The anchor keeps its two jobs — what the prompt saw, and where
watchers cut the view while `pending` runs — and the head register always
names the newest message.

**A mention is never dropped.** When a turn finishes and the newest message
is a person's mention the answer does not cover, the box starts the next turn
itself (the same loop, spawned, no HTTP). Tool budget, TTL, Stop and the
reaper all still apply. The parse is the assistant's own name after an `@`
(`assistant.name`, never a knob key): case-insensitively, ending at a word
boundary, so `@lyraxyz` is somebody else's handle. The check is about
messages **above the anchor the prompt ended at**, so the box's own answer is
never news to itself and a second chained turn needs a second person to have
spoken. The chain's own turn runs as the member who spoke, with their name
and nothing else of theirs — no token, no caps, no per-person tool narrowing
— because none of it is in hand by then.

**The registers are the conversation's.** Head, title, effort and the room
are written under the conversation's **owner** — whichever member's save
moved them — because the fold merges registers last-writer-wins under
`(counter, author, op_id)` and counters are per author: were they written
under whoever saved, the member who has said the most would out-vote every
later save, and a message could be left off the head path by a register that
had nothing to do with it. Messages keep their own authors — a person says
their own words — and `Seen` stays the member's alone.

**The context is the room.** An addressed turn reads the whole head path —
what people said while the box was not addressed included — and the answer is
authored by the box (`box_name`, as today). The context guard (§9, P5)
counts the prompt, not the room: a chatty week can hit the wall even though
Lyra rarely speaks, which is the honest reason compaction is the named
deferral and not a refactor.

---

## 5. Unread, and the device that was away

**A watermark, not a cache.** `Seen { conversation, user, node }` is the
member's own last-seen node. A row is unread when the head path holds a
message **after** that node whose **author is not you** (your own messages
never make a room unread, wherever they were typed), or when the watermark
is no longer on the head path at all (someone edited or dropped around it —
the safe direction is always *more* unread, never less).

**Marking read is a scene, not a click.** The device advances the watermark
when the conversation is **mounted and the window is visible and focused** —
the same "in front" the notification budget already uses, one notion for the
whole app. It sends the head node it rendered, debounced (~1 s), on open, on
each new view while in front, and on the way out. Hidden, backgrounded, or
another island in front: nothing is marked. A read you did not do is worse
than a dot you did not clear.

**The device that was away — the fifty-chat case.** The dot is computed from
the *member's* watermark, never from the device's cache, so a laptop that
wakes after a week of phone activity shows exactly what nobody has read:
usually nothing, occasionally the real thing. Were the watermark local, that
laptop would show fifty phantom unreads, and every fix for it (a timestamp
cutoff, a "newer than yesterday" filter) would be a lie that hides real
messages. The one device-local thing left is the **bubble budget** (§6) —
and its rule is that a device only bubbles a room **it already knew**: no
cache entry, no bubble. A fresh install is a dot, never fifty bubbles.

**Private by construction.** The watermark is written only by its member,
read only by their views, and pinged only to their sockets. It is not a read
receipt: nobody else learns that you looked (`docs/notifications.md`'s
"answerable items need no seen-state" is a different mechanism — this one is
a position, not a notice).

---

## 6. Notifications — a row for the chat table

`docs/notifications.md`'s projection contract grows one row:

| Row | The ping (emitter, audience) | The view | The diff | Clears by |
|---|---|---|---|---|
| A room turned unread | `conversations` / `conversations/<id>` — tavla, **every member** of the room | `conversations` (row `unread`, `last`) | a room this device already knew, now unread, not in front | reading it — self-clears with the watermark |

- **Composition is local, from `last`**: `Lyra finished in Groceries.` /
  `Anna wrote in the kitchen.` Coalesced to **one bubble per kind**
  (`3 chats have new messages.`), one stable notification id so a second
  replaces the first — the budget `docs/notifications.md` already specifies.
- **In front is quiet *and* read**: the same rule advances the watermark, so
  a bubble and a dot can never disagree.
- **Nothing new is stored.** The wake is still an empty POST; the told-set
  stays device-local (`nodes/<slug>/notices.json`); the words come off a view
  the device fetches anyway.
- **A click opens the room** at the head — the shell's `talebox://open`
  path (the bridge clicks an `<a>` so `navigate()` and `show()` both run).
- The web tab's half (title, favicon dot, and — where the browser allows it
  and the tab is hidden — a Web Notification) is the cheap follow-up
  `docs/notifications.md` already names; the app's half is one more kind in
  `app/src-tauri/src/notify.rs`.

---

## 7. What the room does not change

- **The sync contract** (`docs/tavla_sync.md`) — views replace wholesale,
  pings mean refetch, `pending` is message-shaped, the ghost dies by `seq`.
  A room is more authors, not more disciplines.
- **The pen and the failure table** — Stop, the grace, the reaper, the idle
  deadline, the SSE path for plain clients.
- **Effort, thinking, attachments, charts, claims** — per conversation, as
  today; `claims.rs` re-derives what a room's files reference, so a shared
  image stays alive whether the asker or Lyra put it there.
- **The files are still the fold's view** — nothing here makes the markdown
  a source of truth, and `materialize_all` still repairs them at boot.

---

## 8. The voice

The room's sentences are the tale's (`docs/tales/`, `first_boot.rs`), and the
notification's are the tersest form of them:

| When | The words |
|---|---|
| A room turned unread, one | `Lyra finished in Groceries.` · `Anna wrote in the kitchen.` |
| Many | `3 chats have new messages.` |
| You are at the wall (§9 P5) | `This chat is full (150k tokens). Start a new one, or drop older messages.` |
| A file the model cannot read | `I couldn't read that one — here's its name and where it lives.` |

No ids, no counts of bytes, no knob names, no URLs.

---

## 9. The near-term set — agreed, lands first

Each phase pays alone; the generalization (§1–§6) is not a prerequisite for
any of them.

| # | Phase | Seams | Size | Gate |
|---|---|---|---|---|
| P1 | **Small correctness** — the charts door gets `auth_required` (it is the one tavla route with a public fallback today) and keeps exactly the §2 line: members only, with the *room's* membership check as the owner check when rooms land (per-user ownership would be wrong — a chart drawn in a room is the room's). Tool results get a cap (~64 KiB, tail `…[truncated]`) so one `execute` or a scraped page cannot eat the prompt, the tree and the wire; the pending-vs-saved node-key drift gets a test and an honest sentence in `turns.rs` (the key is a placeholder, not a promise — the save rekeys); `The model didn't answer. Try again?` loses the question tag (`docs/voice_audit_2026-09-12.md`), both sites | `serve.rs`, `ends.rs`, `engine/executor.rs`, `proxy.rs`, `turns.rs` | XS | `agent test tavla`, `agent check` |
| P2 | **Blind cells** — a fresh agent under the blind rule (contract: `docs/tavla_sync.md`, `docs/promises.toml`, this doc, the fold's section of `docs/family_services.md`); `slepau/talebox/tests/it/tavla_blind.rs`, findings recorded in `docs/matrix.md`. No fixes in this phase | new test file, `docs/matrix.md` | S | cells green, or findings logged unfixed |
| P3 | **Search** — input at the **top of the drawer**, `+ New chat` moves under it; results replace the list while typing; Enter opens the top hit. Server: the `search` `Ask` of §3 | `socket.rs`, `App.svelte`, `store.js` | S | `agent test tavla` + `search.test.js` over the pure matcher |
| P4 | **Export, identity, timestamps** — one `⋯` in the chat header (hidden until hover): *Download .md*, *Copy .md*. The header titles the room, and the empty state names the model (§0). Per-message time on hover, from the node's `at` | `ends.rs`, `serve.rs`, `view.rs`, `App.svelte`, `AssistantMessage.svelte` | S | `agent test tavla` |
| P5 | **Context guard** — capture `usage.prompt_tokens` from the upstream's final frame (dropped today), estimate between turns, refuse past `assistant.context` (default 150k) with the §8 sentence and nothing else; invisible otherwise. The backend's own window (llama.cpp's `/props`) is a **named gap**, §12. **Compaction is deferred, named** | `proxy.rs`, `types.rs`, one knob row | M | `agent test tavla` |
| P6 | **Documents** — attachments grow a document path: text PDFs via a new kurji converter (`pdftotext`-shaped, mirroring `pdftoppm` in `db/task/convert.rs`), scanned ones as bounded page renders (kurji already does this) when `models.vision` is on; the existing word/picture budgets, per-page caps, and `pages 1-8 of 40` said in the prompt | `attachments.rs`; `kurji/db/task/convert.rs`, `plan.rs` | M | `agent test tavla`, `agent test kurji` |
| P7 | **Notifications** — §6: the row in `docs/notifications.md`, `last`/`unread` in the view, the web title/favicon/hidden-tab bubble, the app's kind and budget | `view.rs`, `socket.rs`, `notify.rs`, `store.js`, the doc | L | the budget's unit tests; `test app` prints the notice — **not run**: `app check` is green, the by-hand gate is §11 |
| P8 | **Offline sends** — the box dedupes a client-minted message id (`client_id`, recent ids per conversation, **in the box's memory**: a restart forgets them, and the residue is one duplicate message the room can see) so a retry after a lost reply is a no-op; the device queues the ghost with a *queued* state and drains on reconnect | `ends.rs`/`proxy.rs`, `sync.js`, `store.js` | M | `agent test tavla` + a `sync.test.js` resend cell |
| P9 | **The queue — deferred, as agreed.** OpenAI exposes no waiting state (a slow first token, or a 429 `Retry-After`; llama.cpp just queues). The honest version is ours — a `waiting` mark on `pending` behind a real concurrency gate — and it waits for that gate. Until then: one truthful sentence instead of "The model went quiet" when a queued turn dies at the idle deadline | one string | XS | — |

**Landed.** P1–P6 on 2026-09-16 (see the notes on P1, P5 and P2 above); P7
and P8's device half, with the generalization's steps 1–5, on 2026-09-17. P9
shipped as its one sentence, and §11 is the by-hand gate still to run. The
blind hunt's findings are in `docs/matrix.md`.

**The generalization, in build order** (steps 1–5 landed; 6 is this line):

1. **The verbs** — `MembersSet` + `Seen` in `spine.rs`, the fold, `materialize`
   (per member), and the vocabulary's four tests (two boxes converge on
   membership; a watermark never unreads; a non-member's doors 404; a room's
   head is the newest message). Gate: `agent test tavla`. **Landed.**
2. **The doors** — `/conversations/{id}/messages`, `/seen`, `/export`, the
   membership checks, `Turns` keyed by conversation, the mention parse and
   the chain rule (§4). Gate: `agent test tavla`; P2's cells re-run.
   **Landed** — the four vocabulary tests are all in the tree.
3. **The views** — `members`/`last`/`unread`, `author`/`name` on messages,
   and the prompt's speaker prefixes. Gate: `agent test tavla`, plus the
   P2 cells that cover the view. **Landed.**
4. **The web** — the picker (roster + faces), the member chips, the room's
   composer (plain door vs the OpenAI door), edit/retry hidden in rooms.
   Gate: the `web` tests only — the user's watch is the build. **Landed.**
5. **Notifications and unread in the UI** — §6 plus the dot and its
   "in front" rule. Gate: `test app` for the app's half. **Landed** (the
   lane was not run; `app check` is green and the by-hand gate is §11).
6. **Docs close** — `docs/family_services.md`'s tavla vocabulary, this
   document's status line, `docs/notifications.md`'s row, `atlas render`
   (the picker is a new island surface).

---

## 10. Deferred, named

- **Cross-household chat** — per-conversation keys, a handshake, and a
  threat model. Its own design; §0's honest limit is what it replaces.
- **Typing, presence, read receipts as a social feature** — the watermark
  stays private; a "seen by" is a different thing and a different promise.
- **Reactions, threads, replies** — the tree can hold them; nothing here
  needs them.
- **Compaction** — P5 is a wall, not a memory. Trimming or summarizing a
  room's history is the next real design, and the wall is what buys time.
- **The queue** — P9, waiting for a concurrency gate.
- **Voice** — `models.transcriber` is lanli's door today; a chat that
  listens is its own phase.
- **Retention** — nothing in the house expires on its own. A room's facts
  are forever until the tombstone.

---

## 11. The ritual — acceptance, by hand

The sync contract's list (`docs/tavla_sync.md`) still holds, and the room
adds:

- [ ] Anna and John in one room on two boxes; a message from either lands on
      both, in order, attributed
- [ ] Lyra named mid-conversation answers; named twice while busy, twice
      afterwards, nothing lost; unnamed messages get no answer
- [ ] Anna's message typed while Lyra is answering appears **before** the
      answer, on every box — no branch, no vanished line
- [ ] read on the phone, the laptop (woken from sleep) shows no dot; unread
      everywhere it truly is
- [ ] a phone that was off for a day bubbles once, not per room
- [ ] a fresh install shows dots, never a bubble storm
- [ ] a non-member (a guest, an unlisted account) gets a 404 from every door
- [ ] the export downloads what the transcript shows
- [ ] a document attached in a room: the model reads what it can, names what
      it cannot

---

## 12. Honest residue

- **The household's boxes can read the house's chat.** Stated, not fixed.
- **A watermark can lag** a second behind the eye (the debounce). The dot
  may show for a beat after you look; it never hides a message.
- **A room's file is written once per member**, so five members is five
  writes on every box. Fine at household scale; named in §1.
- **The assistant's context is the room**, so a chatty week costs prompt
  length even if Lyra rarely speaks — the wall (§9 P5) is what makes that
  visible, and compaction is the fix.
- **The wall's number is the box's own estimate** (P5): the backend is never
  asked which window it really has, because no verified `/props` shape lives
  in the repo and a guessed one could refuse healthy chats. So the knob is
  the only number — on a box whose model window is smaller, the model's own
  refusal arrives first. Every finished turn logs the model's
  `usage.prompt_tokens` beside the estimate, so a keeper can see the drift.
- **A drop that would empty the view is a silent no-op today.** The P2 blind
  hunt found it (`docs/matrix.md`, the 2026-09-16 entry): the door answers
  `200`, saves and pings, the head is cleared, and the view falls back to the
  newest leaf — so the message the person removed is back and the ✕ did
  nothing. The *call* — should dropping the only turn empty the chat, take the
  chat with it, or refuse with a sentence? — is still to be made; the cell
  waits `#[ignore]`d, named, until it is.
- **A plain OpenAI client's unaddressed line in a room still starts a turn.**
  The OpenAI door is compat and unchanged — "saves a person's message and
  starts a turn" — so §0's "it answers only when named" is kept by the room's
  own composer (plain door for chatter, the OpenAI door for a mention), not by
  the door. A household's own devices obey it; a curl does not.
- **A chained turn runs without the mentioner's token.** The mention is
  answered by the same loop, spawned at the finish with the member's name and
  nothing else of theirs (no cookie is in hand then), so a tool that acts for
  a person — a media read, `gen_image`, `find_photos` — finds no credential
  for that turn.
- **The owed queue is in memory** (the web's): a page reload drops what was
  waiting, and a box restarted between a save and its retry forgets the
  `client_id` (`once.rs`) — one duplicate either way, visible and deletable.
- **A phone woken cold hears no rooms.** The doorbell and the desktop carry
  the tavla wire; `Shell::start_alone` carries only the primary, so a phone
  that started with nothing warm begins without the chat row
  (`docs/notifications.md`'s residue).
