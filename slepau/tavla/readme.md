# tavla

An OpenAI-compatible LLM proxy with local tool execution (web search, charts,
image gen via ComfyUI, weather, shell, …) and a Svelte chat app
(`web/apps/tavla`). It sits in front of any OpenAI-compatible backend
(llama.cpp et al.) and gives it function calling even when the backend has
none. Conversations persist as branching trees serialized to Markdown
(`docs/conversation_format.txt`).

## Not wired in yet

Tavla is **not a workspace member** — it keeps edition 2024 and newer deps
(reqwest 0.13, rand 0.10, …) until the workspace catches up. The empty
`[workspace]` in `Cargo.toml` keeps it standalone; the wire-in checklist
lives right above it. Until then it also isn't in `config/routes.toml`, so
no lane routes to it and it serves its own web dist as a fallback.

## Running it

```sh
cp config.example.toml config.toml   # set your upstream (gitignored)
cargo run                            # from slepau/tavla; binds :9001
```

The web app builds with the rest (`yarn watch` in `web/`, target `tavla`);
in debug the service serves it from `web/dist_watch`. Data (conversations,
generated charts/images, `system_prompt.md` override) lives in `.tmp/tavla`
in debug, `./data` in release — `TAVLA_DATA` overrides.

Env overrides: `TAVLA_HOST`, `TAVLA_PORT`, `TAVLA_UPSTREAM_URL`,
`TAVLA_UPSTREAM_SMALL_URL`, `TAVLA_CONFIG`, `TAVLA_WEB`.

Zero auth, by design: it trusts its network. Keep it on loopback/LAN, or put
the front door (or basic auth) in front of it — proper household auth comes
with the wire-in.
