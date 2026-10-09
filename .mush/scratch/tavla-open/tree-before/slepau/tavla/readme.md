# tavla

An OpenAI-compatible LLM proxy with local tool execution (web search, charts,
image gen via ComfyUI, weather, …) and a Svelte chat app (`web/apps/tavla`,
a shell island at `/app/tavla`). It sits in front of any OpenAI-compatible
backend (llama.cpp et al.) and gives it function calling even when the
backend has none. Conversations live in a spine of facts
(`src/conversation/spine.rs`): messages are facts, head/title/effort are
registers, and the branching Markdown tree (`docs/tavla.md` §1: one markdown
file per member per conversation, `conversations/<member>/<id>.md`) is the
fold's materialized view.

A slepau like the others: `auth`'s cookie decides who is asking, nginx (or
the node's own front door) serves the web dist and routes `/tavla/` here
(`config/routes.toml`, port 4008), and the one binary carries it alongside
auth/chunk/kurji/vreji.

## Running it

```sh
nu -c 'source scripts/source.nu; dev service tavla'   # config/tavla/dev.toml
# or the whole box:
nu -c 'source scripts/source.nu; dev up auth chunk kurji tavla'
```

The web app builds with the rest (`yarn watch` in `web/`, target `tavla`).
Data (conversations, generated charts, `system_prompt.md` override) lives in
`<home>/tavla` — the box's home (`TALEBOX_DATA`, else the folder beside the
binary) plus tavla's name, with no environment of its own to re-point it.

Env (via `common::conf`, `TAVLA_{NAME}` then `{NAME}`): `SOCKET`, `URL`,
`KURJI_URL`/`KURJI_SOCKET`, `SEARCH_ENGINES`, `MAX_ITERATIONS`,
`PROBE_HOST`, `TOOL_WHITELIST`. **The models are not env any more**: which row
answers which job is the keeper's Models list (`common::models::ask`) —
`models.thinking` for a turn, `models.quick` for a prompt rewrite,
`models.draw` for a picture.

## Every device, one conversation

The box owns the conversation; a device renders the last state it
received, whole. Open the same chat on your phone and your laptop and it
is the same chat: send from one and the other sees your message before
the first token, then the answer growing as it lands. Close the app
mid-answer and the answer finishes anyway — the turn belongs to the box,
not to the connection that asked. The replication contract, kill list
and acceptance ritual live in `docs/tavla_sync.md`; the short of it is
**one truth, dumb devices** — anything streamed is decoration, so losing
it costs animation, never the message.

- **`/tavla/stream`** (`src/socket.rs`) carries the views, each scoped to
  whose token is asking: `conversations` (the sidebar rows, each with
  `running`), `conversations/<id>` (the transcript: `{seq, messages,
  pending}` — the tree's path to its *head* folded into render-ready
  messages, `src/conversation/view.rs`) and `user` (the defaults new
  chats start at). Every save commits its new nodes and registers to the
  spine, re-renders the file from what the log folds to, and pings both;
  `seq` is the conversation's number of facts, recomputed by the fold,
  never a file counter. An id the box doesn't know yet answers the empty
  transcript.
- **The log is the family's copy** (`src/relay.rs`): a box's
  `conversation::spine` holds one fact per message (`MessageAdded`, with a
  content-derived node key — `node_key(parent, author, counter, message)`,
  so two boxes' concurrent children never collide), plus `HeadMoved`,
  `TitleSet`, `EffortSet` and a `ConversationDeleted` tombstone. A
  transcript is the union of its messages ordered by `(counter, author,
  op_id)` and attached by parent; the registers are last-writer-wins under
  the same order. The facts face is registered on the node's plane
  (`common::node::Intake`), so another box's cargo lands here — parse,
  verify the proving box, adopt and fold in one transaction, materialize
  the changed files — and this box's saves ride the same log out. Boot
  signs with the box's node key when it has one, and repairs stale files
  from the log.
- **A turn is a record on the box** (`src/turns.rs`), and the view tells
  its story: while it runs, `pending` is the answer so far, shaped
  exactly like the message it will become — same parts, its `node`, the
  `reasoning` so far — and the box pings `conversations/<id>` at most
  ~4/s while it grows (the turn-end save's ping and the pen's release,
  right after it, settle everyone).
  There is no event vocabulary on the wire to the UI, and the box never
  shows the same node in `messages` and `pending` at once. The UI sends
  `detach: true` and gets `202 {conversation, seq}` back before the
  first token; it mints new conversation ids itself (`xxxxx_xxxxx`), so
  a new chat never has a draft state and a retried POST can't make two.
  Plain OpenAI clients get SSE on the POST itself (no `detach`) — that
  path is compat, and the web UI never reads it. One turn per
  conversation: a second send while one runs is a 409. Stop is
  `DELETE /conversations/<id>/turn`, from any device; what was said so
  far is kept, and any tool still out answers with a note so the tree
  stays well-formed. No turn can lock a conversation for good: the
  record is the pen, and a loop that dies gives it back on the way out,
  Stop takes it after a 5 s grace, and a reaper takes whatever has said
  nothing for 15 min. A hung upstream ends the turn with a sentence at
  a 5 min idle deadline (`TAVLA_UPSTREAM_IDLE_SECS`; connect 10 s).
- **The door**: the `/v1/*` passthrough is members only, bodies cap at
  2 MiB, and every address is rate-limited the way every slepau's is
  (`common::utils::rate_limit`; charts get the relaxed tier).
  Conversation saves are tmp-then-rename, and a file that won't parse
  is never written over.
- **The head** (`ClientMetrics::head`) is where the conversation currently
  ends: the leaf every device sees and the node a named conversation's next
  turn continues from. Forks (edit, retry) and dropped messages
  (`PATCH /conversations/<id> {drop: <node>}`) move it; the branches they
  leave behind stay in the file.
- **Effort lives on the conversation** (`effort`, and `effort_used` for
  what the last turn ran with — their disagreement is the "next reply
  re-reads the whole chat" warning, the same on every device). The box
  applies it when it builds the upstream request; a body that names its
  own `reasoning_effort`/`enable_thinking` wins and is written back. New
  chats start at the user's default (`data/users/<user>.json`,
  `PATCH /user`). Changing a conversation's effort is
  `PATCH /conversations/<id> {effort}`, refused with a 409 while it is
  answering.
- **Thinking is live and kept**: it rides `pending` as a `reasoning` part
  while the turn runs — every watching device sees it — and the turn's save
  writes it into the tree, so a saved answer shows the same thinking on
  every device (`docs/tavla_sync.md`). It is not `content`: copy takes the
  words the model said, not the ones it thought. **Upstream the thinking
  reaches the model whole**: a step's own goes back with it, because the tool
  loop has to stay a token-exact continuation of what the engine already
  holds, and every earlier turn's goes back with *its* turn — the prompt
  carries history's reasoning too (the owner's ruling, 2026-10-04: *history
  thinking ALWAYS reaches upstream*). Only a *client's* `reasoning_content`
  is cleared, at the door.
- **Files are references, and the prompt is the only place bytes land**
  (`src/attachments.rs`): a message carries `attachments` — media ids in
  kurji — the transcript shows them as chips and thumbnails, the file keeps
  a `[File: <name> /kurji/<id>]` clause, and `src/claims.rs` reads that
  clause so GC keeps the bytes. The composer uploads on pick — paste and
  a drop too: `POST /kurji`, raw bytes, through the web tree's uploader —
  and posts only the record's id and name, so a message may be files and no
  words at all. A turn asks kurji what each record *is* (a
  `HEAD`: the type and the size, never the name the uploader gave it) and
  then hands the model what it can take: a picture at the rung a vision
  model reads (JPEG, ~1000px — never the original, which history would
  re-send every turn) when the thinking row carries `image>text`, a text
  file's own words,
  and a name with its route for anything else (a pdf, a zip, a movie).
  Bounds: 8 files per message, 4 MiB per picture, 64 KiB per text file and
  256 KiB of words per prompt; past them the file is named, not inlined, and
  a fetch that fails is a sentence in the prompt rather than a failed turn.

Inside the Talebox app the shell's core carries `/tavla/stream` beside
chunk's and kurji's (`app/readme.md`), read-only with its own cache, so
the same views answer there — last-known when the box is out of reach.

## The sharp edges, decided

- **`execute` is admin-only or nobody**: it has to be named in
  `TOOL_WHITELIST` *and* the asking token has to carry the admin flag.
  The default whitelist never includes it.
- **Generated images go to kurji, not tavla's data dir**: `gen_image`
  POSTs each image to kurji with the asking user's own token, the
  conversation references `/kurji/<id>`, and `src/claims.rs` keeps kurji's
  reference registry told so GC keeps the bytes. Charts stay tavla's own
  files (`/tavla/charts/…`) — they are derivable from the transcript, so
  they aren't records the way images are.
