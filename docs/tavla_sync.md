# Tavla sync — one truth, dumb devices

How a conversation reaches every device that's watching it, and why the
mechanism is small. This is the contract for the replication rewrite:
tests are written against this document, not against the code.

## The stance — decided

**The box owns the conversation. A device renders the last state it
received, whole. Anything streamed is decoration over that state —
losing it costs animation, never the message. No device is special:
the device that asked and the device that watches run the same path.**

## Why (what kept breaking)

Tavla ran two sync disciplines at once. Views are state-based: a save
pings, a device refetches, whole values replace whole values —
idempotent, order-blind, self-healing on reconnect. Turns were
op-based: numbered events applied exactly-once and in-order, with
cursors, gap detection and snapshot recovery. The device merged the two
("is the live message already in the saved view?", "has the view caught
up to the turn that ended?"). Every duplicate answer, vanished reply
and reload-desync lived at that seam — and because the stream was
load-bearing, a stalled stream meant *no answer at all* rather than a
less pretty one.

This contract keeps one discipline. State-based, everywhere.

## The protocol

### Views (over `/tavla/stream`, as today)

- `conversations` — the sidebar rows; each row carries `running`.
  (The separate `turns` resource is gone.)
- `conversations/<id>` — the transcript:

  ```
  {
    seq,       // bumps on every save of this conversation
    messages,  // the head path, render-ready, one node id each
    pending,   // the turn in flight, or null
  }
  ```

- **`pending` is message-shaped**: the same schema the finished message
  will have — partial parts (thinking so far, text so far, tool parts
  possibly still unfinished), plus its `node`. A device renders it exactly
  like a message. There is no event vocabulary on the wire to the UI, and
  no field a message has that `pending` doesn't.
- **A message's files are references**: `attachments` is a list of
  `{id, name, url, image}` — a media record in kurji, a name for the chip,
  the route it is served at, and whether the *name* says picture (the
  thumbnail's hint, nothing more; what the model is handed is decided by
  the record's own type, `slepau/tavla/src/attachments.rs`). The bytes never
  ride a view, a save or a fact.
- The box never shows the same node twice: if the finishing save has
  already landed in `messages`, that fetch answers `pending: null`.
  Deduplication is the box's job, never a device's.
- **The save and the turn are two moments**: a fetch in the gap between a
  send's save and the turn's registration answers the pre-turn state —
  the ask in `messages`, `pending: null`, the answer not yet saved. It is
  complete and well-formed, but it is not "the turn is over": a device
  that wants the answer polls to the **save** (the answer in `messages`),
  never to `pending: null` alone (`slepau/tavla`'s
  `sync_contract::the_finish_gap_answers_the_state_before_the_turn` pins
  the gap).
- A well-formed id the box doesn't know yet answers the empty
  transcript `{seq: 0, messages: [], pending: null}` — a chat exists
  once its first send saves.
- `user` — defaults for new chats, unchanged.

### Pings

- Every durable change (user message saved, turn ended, stop, title,
  fork, drop, effort) saves, bumps `seq`, and pings
  `conversations/<id>` and `conversations`.
- While a turn streams, the box pings `conversations/<id>` at most
  ~4/s — throttled, leading edge immediate, trailing edge covered by
  the turn-end save's own ping. Pings carry no value; a ping means
  "refetch".

### Send

- `POST /tavla/v1/chat/completions` as today (the OpenAI-compatible
  path), `detach: true` from the web UI.
- A new chat's id is minted by the device (`xxxxx_xxxxx`) — creation is
  idempotent; a retried POST cannot make two conversations.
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

1. Render the last view received. Replace wholesale.
2. Drop a view whose `seq` is lower than what you hold; accept equal
   (`pending` grows without a save).
3. On reconnect, refetch every subscription (the socket store already
   does this).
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
  next step's thinking. It is not `content` (copy and search see the words
  the model said, not the ones it thought).
- **Upstream, thinking stops at the turn.** A step's own thinking goes back
  with it — the tool loop has to stay a token-exact continuation of what the
  engine already holds, and the box's own `[Using tools: …]` aside is part
  of that step (it is part of it on every device too, so the live view and
  the saved one agree) — and history goes without any: the prompt carries
  thinking only for steps after the last user message, which is exactly the
  turn in flight (`proxy::inject_params`, `proxy::execute_tool_batch`). A
  backend that refuses `reasoning_content` in history, and one that wants its
  own last words verbatim, are both answered by the same rule.

## How it degrades

| failure | cost |
|---|---|
| a ping is dropped | next ping (≤250ms mid-turn) or the turn-end save heals it |
| socket dies mid-turn | reconnect refetches; the pending-so-far renders |
| upstream never streams | `pending` stays thin; the turn-end save delivers the whole answer — animation lost, message never |
| upstream hangs — never answers, or goes quiet mid-answer | the turn ends at the idle deadline (5 min of silence, not of length) with a sentence; what was said is kept; the conversation is free |
| the turn's loop dies — a panic, a restart, a plain client hanging up | the turn leaves the registry: its own guard on the way out, Stop, or the reaper (15 min of silence); the next send is a new turn |
| duplicate / reordered delivery | replaced wholesale or dropped by `seq`; a no-op |
| device slept through everything | its first refetch is the whole truth |

The worst case of every row is cosmetic. That is the point. The two
hang rows cost the tail of one answer, never the conversation: the
record of a running turn is the pen, only the turn holding it writes
the file, and a turn that lost it ends without writing.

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

- **`seq`** — one integer, two jobs: the ghost's death and the stale
  guard. If the ghost ever goes, devices stop reading `seq` entirely.
- **The ghost** — the one latency concession. Two rules, no matching.
- **Device-minted ids** — idempotent creation, ~15 lines.
- **One turn per conversation, 409** — the whole concurrency story.
- **The markdown tree, forks, head, effort** — untouched. This
  contract is about replication, not the data model.
- **Thinking in the tree** — the transcript is the whole message, thinking
  included, so the device's copy of what it watched is gone
  (`lib/storage.js`'s `local`, `with_thinking`).

## The tax, and the escape hatch

While a turn streams, every subscribed device refetches the transcript
at ~4/s — wire cost scales with transcript length for the turn's
duration. At chat scale this is nothing; a long chat over LTE is tens
of KB per answer. If it ever hurts: push
`{resource: "pending/<id>", value}` carrying the accumulated pending,
where same-node-and-longer wins and anything else drops. Decoration by
construction — specified no further on purpose.

## Build order

0. Baseline commit of the current tree, so the demolition has a clean
   diff.
1. **Box**: `pending` composed into the transcript view; throttled
   pings; receipt shrunk; `turns/<id>` resource, replay endpoint and
   per-event broadcasts deleted; `running` folded into
   `conversations`. Gate: `agent test tavla`, plus one new test — at
   every point in a scripted turn (before, mid-stream, mid-tool,
   after stop, after end) fetch the view and assert it is complete
   and message-shaped.
2. **Devices**: `store.js` down to the four rules; `compose.js` and
   the sse remnants deleted; `App.svelte` keyed on `node`. Gate:
   `yarn test`, then the ritual below.
3. **Sweep**: revert `core.rs is_transient`, rewrite the tavla readme
   to match this doc, `atlas render`.

## The ritual — acceptance, by hand

Unit tests validated the halves twice while the whole was broken.
This list is the gate. Two browser tabs, a phone if handy:

- [ ] send from A; tokens land on A and B; both settle identical
- [ ] send from A; reload B mid-turn; B shows the partial, then settles
- [ ] stop from B; both keep the partial
- [ ] kill tavla mid-turn; restart; both recover the saved state
- [ ] airplane-mode B mid-turn; restore; B catches up whole
- [ ] new chat from A; appears on B's sidebar; no draft artifacts
- [ ] send while running: 409 toast, text stays in the input box
- [ ] a plain OpenAI client (curl, no `detach`) still streams SSE
