# Tavla sync — one truth, dumb devices

How a conversation reaches every device that's watching it. This is the
contract: tests are written against this document, not against the code.

## The stance — decided

**The box owns the conversation. A device renders the last state it received,
whole — anything streamed is decoration over it, and losing that costs animation,
never the message. No device is special: asking and watching run the same path.**

## The protocol

### Views (over `/tavla/stream`, as today)

- `conversations` — the sidebar rows; each row carries `running`.
  (The separate `turns` resource is gone.)
- `conversations/<id>` — the transcript: `{seq, messages, pending}` (`seq`
  bumps on every save of this conversation; `messages` is the head path,
  render-ready, one node id each; `pending` is the turn in flight, or null).
- **`pending` is message-shaped**: the same schema the finished message
  will have — partial parts (thinking so far, text so far, tool parts
  possibly still unfinished), plus its `node`. A device renders it exactly
  like a message. There is no event vocabulary on the wire to the UI, and
  no field a message has that `pending` doesn't. **A text part is
  `{"kind":"text","text":"…"}`**, streaming or settled: the words once, and
  the message's `content` is their concatenation — no part repeats them.
- **A message's files are references**: `attachments` is a list of
  `{id, name, url, image}` — the media record in kurji, a name for the chip,
  the route it is served at, and whether the *name* says picture (the
  record's own type decides what the model is handed,
  `slepau/tavla/src/attachments.rs`). The bytes never ride a view, a save or a
  fact.
- **A message carries its own one line**: `preview`, the words as a person
  reads them (`conversation::view::readable_markdown`) — markers gone and every
  word kept, a file's own name when it said none, bounded to `PREVIEW_CHARS`
  (80, the same bound a row's last line takes). It is what a phone's shade and
  bubble can show: Android takes a plain `CharSequence` and renders no
  markdown, so a device never strips `content` itself, and the row's
  `last.preview` and each bubble line come from the one rule
  (`app/src-tauri/src/notify.rs::tail_lines`). `content` stays the words the
  web renders; `preview` is absent when the message said nothing a one-liner
  can show. `pending` carries one too, read from the words said so far
  (`turns::Turn::pending`).
- The box never shows the same node twice: while a turn is on the record,
  `messages` cut at its anchor and the turn's own answer rides `pending`;
  the fetch that follows the finishing save finds the answer in `messages`
  and answers `pending: null`. **A person's message that landed above the
  anchor does not ride anything**: it is shown where it landed, while the
  turn is still streaming — a 202 is never a message that waits for
  somebody else's turn (`docs/tavla.md` §4). That dedup is the box's job,
  never a device's.
- **The turn rides `pending` to its last write** (`TurnState::finish`): it
  keeps its place on the record until its finishing save is durable, so no
  fetch is answered the state *before* the turn — the ask in `messages`,
  `pending: null`, the answer not yet saved — and a `drop` offered in that
  window is refused (`409`), never accepted and then written over by the
  turn's own save (`slepau/tavla`'s
  `sync_contract::a_drop_under_a_finishing_turn_is_refused_until_the_save_lands`
  holds the window open). A fetch can still be behind a save it has not
  heard about: the save's ping and the pen's release settle every device.
- A well-formed id the box doesn't know yet answers the empty
  transcript `{seq: 0, messages: [], pending: null}` — a chat exists
  once its first send saves.
- `user` — defaults for new chats, unchanged.

### Pings

- Every durable change (user message saved, turn ended, stop, title,
  fork, drop, effort) saves, bumps `seq`, and pings
  `conversations/<id>` and `conversations`. A box 1:1's own one-line name is
  one of these — the same register a rename writes, `docs/tavla.md` §0.
- While a turn streams, the box pings `conversations/<id>` at most
  ~4/s — throttled, leading edge immediate, trailing edge covered by
  the turn-end save's ping and the pen's release right after it (the
  save pings with the turn still `pending`, the release with the answer
  settled). Pings carry no value; a ping means "refetch".
- A ping may say it **may not arm a wake** (`wake: false`): each step of a
  turn in flight pings the sockets so a view refetches, and the wake waits
  for the answer's own end. Absent means "may wake", which is every
  ordinary ping.

### Send

- `POST /tavla/v1/chat/completions` as today (the OpenAI-compatible
  path), `detach: true` from the web UI.
- A new chat's id is minted by the device (`xxxxx_xxxxx`) — creation is
  idempotent; a retried POST cannot make two conversations.
- **The send that mints a chat may carry the room it starts**: `members` and
  `assistant` (§1: the people a picker chose, the box's place among them — a
  group's picker hands over `false`, because a room starts without the box in
  it: her place is the settings screen's checkmark), and
  `title` — the picker's own name field. All three are read only where the door
  mints the conversation, and a name alone mints nothing (a name is not a room):
  on a chat the box already holds they are `PATCH /conversations/{id}`'s
  business. The two doors (`/messages` and the OpenAI-shaped one) read them the
  same way (`ends::born_room`, `ends::born_title`).
- A message's files are references, so the device uploads them first:
  `POST /kurji` (raw bytes, the name in `Content-Disposition`) and then the
  message carries `{id, name}`. The chat POST carries no bytes — and needs
  no raised body cap.
- The box saves the user message *before* replying. The reply is
  `202 {conversation, seq}` — the `node` and `forked` receipts are
  gone.
- A second send while a turn runs is `409`, nothing saved.
- Stop is `DELETE /conversations/<id>/turn`, from any device. The
  partial answer is saved, `seq` bumps, the ping settles everyone. A
  turn whose loop no longer answers the signal is freed all the same
  (a 5 s grace): Stop always leaves the conversation free.

### Device rules — all of them

1. Render the last view received. Replace wholesale. A `conversations/<id>` read
   carrying `{"around"}` answers a **page** — a read of history, not the
   subscription's view — so it is never wholesale-replaced and rule 2's `seq`
   guard does not apply to it (`docs/tavla.md` §3).
2. Drop a view whose `seq` is lower than what you hold; accept equal
   (`pending` grows without a save).
3. On reconnect, refetch every subscription (the socket store already
   does this). In the app there is no reconnect to have: the socket the
   core carries never closes, so the shell's resume edge stands in —
   `talebox://resumed` → `SocketDB.wake` → `refresh` asks every open read
   again, which is what retrieves an answer whose ping died while the
   page was frozen. **The resume edge is only half of it.** It fires when
   the *page* is back, and the same resume pokes a wire a freeze left
   silent and dials it again (`client/src/conn/dial.rs`), so a read sent
   then races the dial — and a read racing the dial is answered from the
   core's last-known view (`app/src-tauri/src/commands.rs::read`, which
   treats `Offline` as "the box couldn't be asked"). The other half is
   the wire's own state, which the core already reports for the honesty
   widget: leaving `offline` for `ok`/`syncing` **is** the reconnect a
   carried socket can never see, and it asks every open read again
   (`web/common/stores/socket.ts`). Without it a socket that asked only on
   resume re-holds the view it had before the freeze and never asks
   again — no ping follows a turn that has ended, and it has no reconnect
   of its own.
4. The ghost: on send, echo the text locally; it dies the moment a
   view with `seq >= reply.seq` arrives — unconditionally, no text or
   node matching. A failed POST returns the text to the input box.
   One turn per conversation means at most one ghost.

There is no rule five. If a device change seems to need one, the
design is being violated somewhere.

### Foreign clients

Plain OpenAI clients still get SSE on the POST itself (no `detach`).
That path is compat, frozen, and the web UI never reads it.
`GET /conversations/<id>/turn` (replay, `caught_up`, `[DONE]`) is
gone — the view's `pending` is the rejoin.

### Thinking

Rides `pending` in RAM while the turn runs — every watching device sees it
live — and lands in the tree when the turn settles, as a `reasoning` part of
the message it preceded. The file keeps it (`[Thinking: …]` on the
assistant's line), so every device shows the same thinking for a saved
answer. **No device keeps a copy of its own.**

Two rules make that safe:

- **In the transcript, thinking is a part like any other** — arrival order,
  preserved: what the model thought, then what it said or called, then the
  next step's thinking. It is not `content` (copy and search see what the
  model said, not what it thought). **How it is drawn is the UI's own**
  (`docs/ui/plan.md`): one line of work at the answer's head, her thinking and
  every call it led to behind one tap.
- **Upstream, thinking reaches the model whole — the model's own words and
  nothing else.** A step's thinking goes back with that step **byte for byte**:
  the box never narrates a tool call inside it (the calls are the message's own
  tools part, `turns::tool_start`, and the reader learns them from the chips),
  because one byte the model never wrote invalidates every token the engine
  holds after it. And **every earlier turn's thinking goes back with *its*
  turn** — the prompt carries history's reasoning,
  so the model reads its own past thinking about this conversation rather than a
  transcript of conclusions (the owner's ruling, 2026-10-04: *history thinking
  ALWAYS reaches upstream*; `proxy::inject_params`, `proxy::execute_tool_batch`).
  A step that only thought is still dropped whole (an assistant turn with
  neither words nor a call), and a *client's* own `reasoning_content` is still
  cleared at the door — that one is not the box's thinking, and it would land in
  the transcript as if it were (`proxy::chat_endpoint`).

## How it degrades

| failure | cost |
|---|---|
| a ping is dropped | next ping (≤250ms mid-turn) or the turn-end save heals it |
| socket dies mid-turn | reconnect refetches; the pending-so-far renders |
| upstream never streams | `pending` stays thin; the turn-end save delivers the whole answer — animation lost, message never |
| upstream hangs — never answers, or goes quiet mid-answer | the turn ends at the idle deadline (5 min of silence, not of length) with a sentence; what was said is kept; the conversation is free |
| the turn's loop dies — a panic, a restart, a plain client hanging up | the turn leaves the registry: its own guard on the way out, Stop, or the reaper (15 min of silence); the next send is a new turn |
| duplicate / reordered delivery | replaced wholesale or dropped by `seq`; a no-op |
| device slept through everything | its first refetch is the whole truth — a reload, a reconnect, or the app's resume edge asking every open read again (rule 3) |

The worst case of every row is cosmetic: the two hang rows cost the tail of one
answer, never the conversation. The record of a running turn is the pen, only the
turn holding it writes the file, and a turn that lost it ends without writing.

## The kill list

| mechanic | why it existed | replaced by |
|---|---|---|
| `TurnEvent` indices + `Snapshot {events, next, done}` | exactly-once ordered delivery to the UI | `pending` in the view |
| `turns/<id>` resource + per-delta broadcasts | ride events to devices | throttled pings |
| cursors, gap detection, snapshot re-request (`store.js`) | repair op-stream delivery | nothing to repair |
| settlement predicate (view `seq` vs `start_seq`, watching for `turn_end`) | decide when live yields to saved | wholesale replace |
| `carried()` / node matching (`compose.js`) | dedupe the optimistic echo against the saved view | the ghost dies by `seq` |
| event vocabulary in the UI (`anchor`, `tool_*`, `turn_end`; `parts.js handle_event`) | the device re-composes a message from events | the box composes `pending` |
| `GET .../turn` replay, `caught_up` | rejoin a live turn | `pending` in the view |
| `turns` sidebar resource | spinners | `conversations[].running` |
| receipt `node` / `forked` | identity matching | dead with it |
| `is_transient` (app `core.rs`) | keep 60/s deltas out of the bridge cache | no high-rate values exist |

## What stays, deliberately

- **`seq`** — one integer, two jobs: the ghost's death and the stale guard.
  If the ghost ever goes, devices stop reading `seq` entirely.
- **The ghost** — the one latency concession. Two rules, no matching.
- **Device-minted ids** — idempotent creation, ~15 lines.
- **One turn per conversation, 409** — the whole concurrency story.
- **The markdown tree, forks, head, effort** — untouched: this contract is
  about replication, not the data model.
- **Thinking in the tree** — the transcript is the whole message, so the
  device's copy of what it watched is gone (`lib/storage.js`'s `local`,
  `with_thinking`).

## The ritual — acceptance, by hand

Unit tests validated the halves twice while the whole was broken. This list is
the gate. Two browser tabs, a phone if handy:

- [ ] send from A; tokens land on A and B; both settle identical
- [ ] send from A; reload B mid-turn; B shows the partial, then settles
- [ ] **in a room, B sends while A's turn is still streaming: B's message is
      on A's screen at once, under the pending answer** (never a 202 that
      waits for the turn)
- [ ] stop from B; both keep the partial
- [ ] kill tavla mid-turn; restart; both recover the saved state
- [ ] airplane-mode B mid-turn; restore; B catches up whole
- [ ] new chat from A; appears on B's sidebar; no draft artifacts
- [ ] send while running: 409 toast, text stays in the input box
- [ ] a plain OpenAI client (curl, no `detach`) still streams SSE
