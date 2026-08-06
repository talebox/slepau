# Routing simplification plan

> **Status: implemented.** All five phases landed. `config/routes.toml` is
> the table, `scripts/nginx.nu` the renderer, `scripts/stack.nu` the one
> stack harness, `scripts/dev.nu` the one-command dev loop. The tracked
> `config/nginx/sites/*.conf`, `config/nginx/nginx.sh` and
> `scripts/start.sh` are gone; `config/nginx/` now holds only `nginx.conf`,
> `mime.types` and `parts/{slepau,stream}.part`.
>
> Three things landed differently from the sketch below, all deliberate:
>
> - **`media.part` is rendered**, not tracked, so `max_body` lives in the
>   table like every other parameter. Its content is byte-identical.
> - **The e2e suite adopted the front-door shape.** Its old hand-written
>   nginx proxied `/` to chunk, so the tests called `/chunks`; they now
>   call `/chunk/chunks`, which is the URL a real client uses.
> - **The relay keeps a regex stream location** (`~ /stream$`). What
>   travels lasna's wildcard server is another box's whole path shape, so
>   `/chunk/stream` has to upgrade too; the exact-match idiom applies to
>   every other host.
>
> All four open questions below are answered by the implementation: the
> dev port is **8000**; the front door is **the union**, minus the relay;
> `WEB_DIST` was not stale but **dead** — no slepau has read it since
> static serving moved to nginx, so it and `WEB_DIST_LOGIN` are deleted
> from every config and an audit test keeps them out; and `talebox
> print-nginx` exists, printing the same generated block on stdout so an
> operator never has to dig the file out of a data dir.

How requests reach slepau — nginx configs, the scripts that mangle them, and
the dev loop around them — has grown six copies of the same truth and three
engines for editing it. This plan collapses them into **one routing table and
one renderer**, makes every generated file disposable, and turns the dev
experience into a single command with no sudo and no `/etc/hosts`.

The URL contract does not change. Both shapes survive: subdomain routing
(`chunk.talebox.dev/app`) for the server, path routing
(`talebox.local/chunk/app`) for a single box, the app, and the guest door.
What changes is that they stop being maintained by hand in parallel.

## The inventory (why this is worth doing)

### Six sources of routing truth

| # | Where | What it declares | Shape |
|---|-------|------------------|-------|
| 1 | `config/nginx/sites/{auth,chunk,media,vreji,samn,zarci,lasna}.conf` | one server block per subdomain, ~90% identical to each other | subdomain |
| 2 | `config/nginx/sites/monolithic.conf` | the same services again, as nested path locations under a `default_server` | path |
| 3 | `config/nginx/sites/talebox.conf` + `0_lasna_server.conf` | the front door again (`/page/`, `/vreji/`, `/emojis`), plus the lasna relay wildcard | path |
| 4 | `slepau/talebox/src/first_boot.rs::nginx_config()` | the whole path shape a fourth time, with `slepau.part`'s headers inlined by hand | path |
| 5 | `scripts/e2e.nu` (inline string, ~50 lines) | a minimal test nginx, hand-written | path |
| 6 | `scripts/app.nu::stack_nginx_conf` | templates #2 with port/root/listen replacements | path |

Per-subdomain confs differ from each other only in: the service name, the
port, which html pages exist (`home`/`index`/`preview`), whether `/` redirects
to `/app` (samn, vreji), whether there's a websocket, and whether media
routes are included. Everything else — the four `include sites/*.location`
lines, the `#KEYS` marker, the `#<name>.access` marker, the `#WEB_MONO` roots
— is copy-paste. Even the websocket location is written three different ways
(`location ~ /stream$`, `location /chunk/stream` + rewrite, `location ~
stream$`) for no reason other than accretion.

\#6 exists precisely because #2 couldn't be used as-is (its `Content-Type`
regression story is documented in `app.nu`) — which is the tell: the tracked
configs are *almost* templates already, but nothing owns them.

### Three substitution engines for the same markers

| Engine | Where it edits | Markers |
|--------|----------------|---------|
| `config/nginx/nginx.sh` (sh + sed) | **tracked files, in place** | `#WEB_MONO`, `#TALEBOX`, `#GIBOS`, `#MEDIA_DIR`, `#MEDIA_CACHE_DIR` |
| `scripts/build.nu::organize_out` (sed on copies in `out/`) | copies | those, plus `#KEYS`→TLS, `#<name>.access`→`access_log`, `#SN_SERVER`/`#SN_DEVICE`/`#SN_DEVELOPMENT`, `400X`→`450X` |
| `scripts/app.nu::stack_roots` (nushell `str replace` on copies) | copies | roots + media aliases + ports |

The first one is the worst: because `run_nginx` seds tracked files in place,
**git-tracked configs carry `/home/rubend/p/slepau/...` in 31 places**. Every
other dev machine dirties the tree on first run, and a fresh clone's configs
point at a stranger's home directory until `run_nginx` fixes them.

### The port map, pinned everywhere

`auth=4001 … zarci=4007`, `+500` for docker, `412X` for test stacks, `4000`
for the node's web listener — currently spelled out independently in
`config/*/dev.toml`, `config/talebox/{dev,prod}.toml`, `scripts/docker.nu`,
`scripts/e2e.nu`, `scripts/app.nu` (`STACK_PORTS`), `scripts/build.nu` (the
`400X→450X` sed), every `sites/*.conf`, `first_boot.rs`, and
`container/talebox.dockerfile`'s comment. Thirteen files know the map; none
of them is authoritative.

### Two stack harnesses

`e2e.nu` and `app.nu::stack_up` are near-identical implementations of the
same machinery: build, wipe a temp dir, `gen_key` with throwaway keys, spawn
services with a merged env record, `fuser -k` leftovers, pid files, liveness
check, `wait_up.mjs`, teardown. `app.nu`'s is the newer and better one (it
templates the real monolithic conf instead of hand-writing one); `e2e.nu`
still carries the older copy.

### The dev tax, today

To get a working stack a human runs, in **five terminals**: `run_web watch`,
`run_nginx` (needs **sudo**, dirties the tree), `run_auth`, `run_chunk`,
`run_media` — after making sure `/etc/hosts` has the `.local` names. Nothing
tells you what you forgot; a missing service is a 502, a missing hosts line
is a browser error, a missing web build is a 404.

Small bugs found while auditing, fixed for free by this plan but worth
recording:

- `run_lasna` loads `config/vreji/dev.toml` (copy-paste; there is no
  `config/lasna/`).
- `monolithic.conf` has its own `/web/` block *without* `expires $expires`,
  while `web.location` (used by everyone else) has it.
- `samn.conf`/`monolithic.conf` use `location ~ stream$`, which matches any
  URI *ending* in `stream`, not just `/stream`.
- `stop.nu`/`status.nu` grep `ps` output for `cargo` — they kill/report any
  cargo process on the machine, not ours.

## The shape of the fix

One tracked table. One tracked renderer. A handful of tracked template
parts. **Everything else is rendered, gitignored, and disposable.**

```
config/routes.toml          ← the table: every service, port, page, flag
config/nginx/parts/         ← slepau.part, stream.part, media.part (unchanged, they're the good dedup)
scripts/nginx.nu            ← render_nginx <flavor>: table + parts → confs
.tmp/nginx/<flavor>/        ← rendered dev/stack output (gitignored)
out/nginx/                  ← rendered prod output (already gitignored)
```

Nothing ever edits a tracked file in place again. `nginx.sh` and the sed
blocks die. The six truths become renderings of one.

### The table: `config/routes.toml`

Everything the six copies disagree about, in ~40 lines. Sketch:

```toml
# The one routing table. scripts/nginx.nu renders nginx configs from it;
# scripts (docker, stacks) and talebox's first boot read the same map.

[web]
port = 4000              # the node's embedded web listener

[slepau.auth]
port = 4001
pages = { "= /" = "auth/home.html", "~ ^/app" = "auth/index.html" }

[slepau.chunk]
port = 4002
stream = true
pages = { "= /" = "chunk/home.html", "~ ^/app" = "chunk/index.html", "~ ^/preview" = "chunk/preview.html" }
media = true             # include media routes on this host

[slepau.media]
port = 4003
stream = true
max_body = "200M"
pages = { "= /" = "media/home.html", "~ ^/app" = "media/index.html" }

[slepau.vreji]
port = 4004
root_redirect = "/app"   # rewrite ^/$ /app
pages = { "~ ^/app" = "vreji/index.html" }

[slepau.samn]
port = 4005
stream = true
root_redirect = "/app"
pages = { "~ ^/app" = "samn/index.html" }
optional = true          # only behind a cargo feature in the node

[slepau.lasna]
port = 4006
relay = { device = 7000, client = 7001 }   # the wildcard proquint server, server flavor only

[slepau.zarci]
port = 4007
stream = true
pages = { "= /" = "zarci/index.html", "~ ^/app" = "zarci/index.html" }
media = true
optional = true

# The front door: what the default_server exposes beside the apps.
[front]
public = { "/page/" = "chunk", "/vreji/" = "vreji" }
pages = { "~ ^/emojis/?$" = "emojis/index.html" }

# Port offsets per lane, replacing the 400X→450X sed and STACK_PORTS.
[lanes]
docker = 500             # 4001 → 4501
stack = 120              # 4001 → 4121, nginx on 8123
```

TOML because that's the repo's convention for config shared across languages
(`config/regex.toml` already crosses Rust ↔ JS; this one crosses nu ↔ Rust).

### The renderer: `scripts/nginx.nu`

`render_nginx <flavor> [--out <dir>] [--listen <port>] [--offset <n>]` reads
the table, writes complete confs plus copies of the parts, and never touches
a tracked file. Four flavors cover every current consumer:

| Flavor | Replaces | Emits |
|--------|----------|-------|
| `dev` | `run_nginx` + `nginx.sh` + `/etc/hosts` | front door as `default_server` **and** one `<name>.localhost` server per slepau, `listen 8000` (no sudo), roots → `$PWD/web/dist`, media aliases from `config/media/dev.toml` |
| `server` | `build.nu`'s sed block (`#KEYS`, `.access`, `#SN_SERVER`, `450X`) | subdomain servers with TLS + certbot paths + per-host access logs, front door, the lasna relay wildcard, docker port offset |
| `device` | the `#SN_DEVICE` branch | front door only (monolithic), device-wildcard `server_name`, `/srv/http` roots, docker offset, no lasna relay server |
| `stack` | `app.nu::stack_nginx_conf` **and** `e2e.nu`'s inline conf | front door only, `--offset 120 --listen 8123`, temp paths, brotli optional |

Two template decisions that keep it honest:

- **The parts stay as includes.** `slepau.part`, `stream.part`, `media.part`
  are the *good* kind of dedup — the renderer copies them beside its output
  so `include sites/slepau.part` keeps resolving. `media.internal` becomes a
  rendered artifact (its two aliases are parameters, and it's the reason
  `#MEDIA_DIR` markers exist today).
- **One websocket idiom.** Every stream location renders as
  `location = /<name>/stream` (path shape) / `location = /stream` (subdomain
  shape) — exact matches, replacing today's three idioms and the
  `~ stream$` overmatch.

The subdomain and path shapes come from the same per-service record, so they
cannot drift: a `location` block for `chunk` is emitted once by one function,
prefixed or not.

### Who reads the table besides the renderer

- `scripts/docker.nu` — its `ports` record becomes `routes.slepau | port +
  lanes.docker`.
- `scripts/stack.nu` (new, see below) — `STACK_PORTS` becomes `port +
  lanes.stack`.
- `scripts/env.nu` — a `load_routes` helper so any script gets the map the
  same way.
- `slepau/talebox` — `first_boot.rs`'s generated conf is produced at **build
  time** from the same table + parts (a tiny `build.rs` render of the
  `device`-ish flavor into `OUT_DIR`, `include_str!`ed). If that feels like
  too much machinery, the fallback is a pinning test: a `#[test]` that
  renders the table and diffs it against the handwritten string, so drift
  fails CI instead of failing a family member's first boot. Either way the
  table is authoritative.
- `config/talebox/*.toml` keep their prefixed `*_SOCKET` lines for now (env
  is the services' config interface, and `common::conf`'s resolution rule is
  out of scope here) — but the config-audit test in
  `slepau/talebox/tests/config_audit.rs` gains a check that they agree with
  `routes.toml`.

## The scripts, consolidated

### One stack harness

New `scripts/stack.nu` owning what `app.nu::stack_up` and `e2e.nu` both
implement: temp dir + throwaway keys + spawn (per-service or `--one-binary`,
the env records parameterized by port table and data dir) + liveness +
`wait_up` + teardown. `app.nu` keeps only the app-specific seeding and
`run_app` glue; `e2e.nu` keeps only test selection and ordering. The service
env records (`AUTH_*`, `CHUNK_*`, …) are built by one function from the
table instead of being spelled out twice.

### `run_*`, `stop`, `status` on one mechanism

- `run_slepau <name>` replaces the seven copy-paste `run_*` bodies: load dev
  env, load `config/<name>/dev.toml` **if present**, `cargo run --bin
  <name>`. The existing names stay as one-line aliases for muscle memory.
  This fixes `run_lasna` loading vreji's config as a side effect.
- Background processes get pid files under `.tmp/run/<name>.pid` (the stack
  harness already does this); `stop_graceful`/`stop_force`/`status_ps` read
  pid files first and fall back to `fuser` on the table's ports — never
  again `ps | find cargo`.

### The one command: `run_dev`

The "make it JUST work" deliverable. One terminal:

```nu
run_dev                      # web watch + nginx + auth + chunk + media
run_dev auth chunk           # just these behind nginx
run_dev --node               # the one binary instead of per-service processes
dev_logs [name]              # tail .tmp/run/*.log
stop_dev                     # reads the pid files, kills only ours
```

What it does, in order, saying so as it goes:

1. `render_nginx dev` → `.tmp/nginx/dev/` (always — it's cheap and it's how
   config changes propagate).
2. Web dist check: if `web/dist` is missing, start `yarn watch` and wait for
   the first build; if present, start watch in the background anyway.
3. Spawn requested services via the stack harness's spawner — dev ports, the
   normal `.tmp/` data (not wiped; this is the dev loop, not a test stack),
   logs + pids under `.tmp/run/`.
4. Start nginx unprivileged: `nginx -p .tmp/nginx/dev -c nginx.conf` on
   `:8000`.
5. Print the door: `http://talebox.localhost:8000` (and per-app
   `http://chunk.localhost:8000`), which of the optional media converters
   were found on PATH, and what's running.

**No sudo** (port 8000; `run_nginx` stays for anyone who wants the real `:80`
experience, now just `render_nginx dev --listen 80` + `sudo nginx -p …`).
**No `/etc/hosts`** — `*.localhost` resolves to loopback by RFC 6761 and the
e2e suite already relies on that; the `server_name ~^chunk` regexes match
`chunk.localhost` exactly as they match `chunk.local`, and the front door is
`default_server`, so `.local` names keep working for anyone who has them.
Log noise lands in `.tmp/nginx/dev/logs/`, ending the tracked-but-gitignored
weirdness of `config/nginx/logs/` (which currently holds real access logs
from 2025).

### Build and deploy

> **Superseded.** This lane — `build_all`/`organize_out`, the `deploy_*`
> commands, the per-service docker images and the standalone tarball — was
> deleted as dead code, and so was P4 below. Shipping is now the release
> lane (`docs/talebox_release.md`) and the one binary. The rest of this
> section is kept as the record of what P1–P3 were planned against.

- `organize_out` drops its entire nginx sed section for `render_nginx server
  --out out/nginx` (and `render_nginx device --out out/nginx_device` for the
  armv7hf lane). `deploy_nginx` rsyncs the rendered dir exactly as it does
  today; `container/nginx.dockerfile` copies it unchanged.
- `standalone_run.sh` stops depending on `nginx.sh`'s env-sed: `build_web`'s
  standalone packaging includes a pre-rendered `stack`-style conf with
  relative roots (`-p` makes nginx resolve them against the extracted
  folder), listening on an unprivileged port. Longer term the standalone
  tarball lane is superseded by the one binary + `first_boot`'s conf anyway
  (that's M3's direction); this plan only stops it from being a fourth
  substitution engine.

## What deliberately does not change

- **The URL contract.** Every path and subdomain URL that resolves today
  resolves identically after: `/<svc>/app`, `/<svc>/stream`, `/login` POST→
  auth GET→page, `/page/`, `/vreji/`, `/web/` with `expires`, media's
  `/_media/` internal redirects, the lasna proquint wildcard. The renderer's
  first acceptance gate is literally a diff against today's output.
- **The parts' behavior.** `slepau.part`'s header set, `stream.part`'s
  upgrade handling, `media.part`'s body size: byte-for-byte the same files.
- **MEDIA_XACCEL's double opt-in.** `media.internal` is rendered wherever it
  was included before, still inert without the env var.
- **The per-service dev loop.** `run_auth` & friends still exist for focused
  work on one service; `run_dev` is composition, not replacement.
- **nginx itself.** No traefik/caddy migration, no docker-compose. nginx is
  the one external routing dependency and it stays; the problem was never
  nginx, it was six hand-kept copies of its config.

## Migration phases

Each phase lands independently and leaves the repo working; nothing is
deleted until its replacement has carried real traffic.

**P1 — the table and the renderer.**
`config/routes.toml`, `scripts/nginx.nu`, parts moved to
`config/nginx/parts/` (with compat symlinks or include-path adjustment).
`run_nginx` switches to rendered output. Gate: `nginx -t` passes on all four
flavors; a normalization diff (whitespace/comments stripped) of
`render_nginx server` against what today's `build_all` writes to
`out/nginx/sites/` shows only intended differences (the stream-location
idiom, the `/web/ expires` fix); manual smoke of `talebox.localhost:8000` +
`chunk.localhost:8000` with the dev stack.

**P2 — the stacks adopt it.**
`scripts/stack.nu` extracted; `app.nu` and `e2e.nu` become callers;
`stack_nginx_conf`, `stack_ports`, `stack_roots`, and `e2e.nu`'s inline conf
are deleted. Gate: `test_e2e` and `test_e2e --one-binary` green;
`run_stack --bundled` manual check (the guest door serving compressed
bundles is exactly the regression class `app.nu` documents).

**P3 — `run_dev` + stop/status on pid files.**
Gate: cold clone → `dev_setup` → `run_dev` → register + note + photo upload
in a browser, one terminal, no sudo, no `/etc/hosts` edit, clean `git
status` throughout. That last clause is the point of the whole plan.

**P4 — build/deploy adopt it.**
`organize_out` sheds the sed block; `deploy_nginx` ships rendered output;
tracked `sites/*.conf` are deleted (parts remain); `nginx.sh` is deleted;
`config/nginx/logs/` is removed from the tree. The personal absolute paths
leave git history's tip. Gate: staging deploy on the server flavor; a device
build boots with the device flavor.

**P5 — the binary's copy.**
`first_boot.rs` conf generated from the table (build-time render, or the
pinning test if we choose the lighter path). `config_audit.rs` learns to
check `config/talebox/*.toml` ports against the table. Gate: existing
`slepau/talebox/tests/` suite, plus first-boot output diffed against
`render_nginx device`.

## Size of the win

Tracked, hand-maintained routing today: ~450 lines across 18 `sites/` files
+ ~25 lines of `nginx.sh` + ~40 lines of sed in `build.nu` + ~70 lines of
templating in `app.nu` + ~50 inline in `e2e.nu` + ~120 in `first_boot.rs` ≈
**750 lines in six dialects, thirteen files knowing the port map**.

After: ~40 lines of table + ~150–200 of renderer + ~35 of parts ≈ **250
lines in one dialect, one file knowing the port map** — plus a dev loop that
is one command, zero sudo, zero `/etc/hosts`, and a permanently clean tree.

## Open questions

- **Dev port.** `:8000` assumed; anything unprivileged works. Worth picking
  one and printing it everywhere rather than making it configurable.
- **`talebox.conf` vs `monolithic.conf`.** They are two front doors (named
  host vs `default_server`) with drifted contents — e.g. only monolithic
  routes `/chunk/` by path. The renderer emits one front-door template used
  for both, which forces the question of what the named host should actually
  expose; current plan: the union, minus the lasna relay.
- **`web/dist/web` in `config/dev.toml`'s `WEB_DIST`** looks stale (no such
  Parcel target); worth confirming while touching the env story.
  *Answered: worse than stale. `common::utils`' `WEB_DIST` is commented
  out and `common::http::static_routes` is an empty router, so nothing has
  read the name in years — nginx serves the dist, and the node serves it
  from `TALEBOX_WEB_DIST`. `WEB_DIST` and `WEB_DIST_LOGIN` are gone from
  every config;* `no_config_claims_to_know_where_the_web_dist_is` *keeps
  them gone.*
- **Whether `first_boot` should gain `--print-nginx`** so an operator can
  regenerate the conf after moving folders, instead of digging the file out
  of the data dir. Cheap once the config is a function of the table.
  *Answered: yes —* `talebox print-nginx` *writes the generated block to
  stdout and nothing else, so it pipes straight into
  `/etc/nginx/sites-enabled/`. It needs no keys, no pool and no data dir,
  which is the point: it works on a box that isn't up yet.*
