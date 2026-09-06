# tavla

An OpenAI-compatible LLM proxy with local tool execution (web search, charts,
image gen via ComfyUI, weather, …) and a Svelte chat app (`web/apps/tavla`,
a shell island at `/app/tavla`). It sits in front of any OpenAI-compatible
backend (llama.cpp et al.) and gives it function calling even when the
backend has none. Conversations persist as branching trees serialized to
Markdown (`docs/conversation_format.txt`), one folder per user.

A slepau like the others: `auth`'s cookie decides who is asking, nginx (or
the node's own front door) serves the web dist and routes `/tavla/` here
(`config/routes.toml`, port 4008), and the one binary carries it alongside
auth/chunk/media/vreji.

## Running it

```sh
nu -c 'source scripts/source.nu; dev service tavla'   # config/tavla/dev.toml
# or the whole box:
nu -c 'source scripts/source.nu; dev up auth chunk media tavla'
```

The web app builds with the rest (`yarn watch` in `web/`, target `tavla`).
Data (conversations, generated charts, `system_prompt.md` override) lives in
`.tmp/tavla` in debug, `./data` in release — `TAVLA_DATA_FOLDER` overrides.

Env (via `common::conf`, `TAVLA_{NAME}` then `{NAME}`): `SOCKET`, `URL`,
`DATA_FOLDER`, `UPSTREAM_URL`, `UPSTREAM_SMALL_URL`, `IMAGE_GEN_URL`,
`MEDIA_URL`/`MEDIA_SOCKET`, `SEARCH_ENGINES`, `MAX_ITERATIONS`,
`PROBE_HOST`, `TOOL_WHITELIST`.

## Every device, one conversation

The box owns the conversation; a device holds a view of it. Open the same
chat on your phone and your laptop and it is the same chat: send from one
and the other sees your message before the first token, then the same
tokens as they land. Close the app mid-answer and the answer finishes
anyway — the turn belongs to the box, not to the connection that asked.

- **`/tavla/stream`** (`src/socket.rs`) carries the views, each scoped to
  whose token is asking: `conversations` (the sidebar), `conversations/<id>`
  (the transcript: the tree's path to its *head*, folded into the messages
  the chat renders — `src/conversation/view.rs`), `turns` (what's answering
  now) and `user` (the defaults new chats start at). Every save bumps the
  file's `seq`, which every transcript view carries, and pings the first
  two; a turn starting or ending pings `turns`.
- **A turn is a record on the box** (`src/turns.rs`): a log of every event
  it emitted — delta chunks and the named ones (`anchor`, `tool_start`,
  `tool_progress`, `tool_result`, `turn_end`, the last with the `seq` the
  finishing save wrote). Its events ride the same stream as the views, so
  they are ordered by construction: `turns/<id>` on request is the
  snapshot so far (`{events, next, done}`), and every event lands as one
  `turns/<id>` broadcast with its index `i` — a gap means re-request the
  snapshot. The UI sends `detach: true` and gets `{conversation, node,
  seq, forked}` back at once; it mints new conversation ids itself
  (`xxxxx_xxxxx`), so a new chat never has a draft state. Plain OpenAI
  clients still get SSE on the POST and on `GET /conversations/<id>/turn`
  (replay, `caught_up`, the rest live, `[DONE]`). One turn per
  conversation: a second send while one runs is a 409. Stop is
  `DELETE /conversations/<id>/turn`, from any device; what was said so far
  is kept, and any tool still out answers with a note so the tree stays
  well-formed.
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
- **What stays on a device**: the model's thinking. It is never in the
  tree, so the device that watched a turn stream keeps its reasoning in
  its cache (`web/apps/tavla/lib/storage.js`) and the others see the
  answer. localStorage is a cache of the views, never the truth.

Inside the Talebox app the shell's core carries `/tavla/stream` beside
chunk's and media's (`app/readme.md`), read-only with its own cache, so
the same views answer there — last-known when the box is out of reach.

## The sharp edges, decided

- **`execute` is admin-only or nobody**: it has to be named in
  `TOOL_WHITELIST` *and* the asking token has to carry the admin flag.
  The default whitelist never includes it.
- **`nsfw` is a claim someday, not a server config**: the `woman` style is
  stripped from the schema and coerced off for everyone.
- **Generated images go to media, not tavla's data dir**: `gen_image`
  POSTs each image to media with the asking user's own token, the
  conversation references `/media/<id>`, and `src/claims.rs` keeps media's
  reference registry told so GC keeps the bytes. Charts stay tavla's own
  files (`/tavla/charts/…`) — they are derivable from the transcript, so
  they aren't records the way images are.
