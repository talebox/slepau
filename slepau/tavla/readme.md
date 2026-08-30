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
