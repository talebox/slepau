# Making slepau definitions

Code on chunk was getting too big. So I restructured things into smaller `slepau` (atoms).

This was the right step given the **explosion** of functionality 
since the project began and all the ideas that have come up since then.

Based on the idea of slepau (atoms). We've made a cargo virtual (because it has no binary of itself) workspace as a top level. And all slepau are inside the `slepau` folder.

---
# Get started

Our scripts can be run with [Nushell](https://nushell.sh/), which is multi-platform. So make sure it's installed.

Development is currently happening on [Arch Linux](https://wiki.archlinux.org/), so that's the only platform these steps have been tested at.

## Always bring scripts into scope `source scripts/source.nu` for each terminal.

`commands` lists what that gets you, with a description of each;
`commands nginx` filters, and `help <command>` has the parameters.

The way this works requests reach Nginx, then get routed to either the static files (web apps), or the running rust services (backend).

So for things to work, <b>Nginx</b> has to be running, there have to be some <b>web static files</b> built, and the <b>rust service</b> you're using has to be running.

<b>The whole thing, in one command</b>

- `dev up` — renders the nginx config, starts `yarn watch`, and brings up
  auth, chunk, kurji, vreji, tavla and lanli in the background, then nginx. The door is
  <http://talebox.localhost:8000> (and `http://chunk.localhost:8000` &co per
  app). **No sudo and no `/etc/hosts` line**: nginx binds :8000 unprivileged
  and `*.localhost` is loopback by RFC 6761. Pids and logs land in
  `.tmp/dev/run/`.
    - `dev up auth chunk` for just those, `dev up --node` for the one
      binary instead of per-service processes, `--port N` for another port.
    - `dev logs [name]` tails the logs, `dev status` says what's up, and
      `dev down` tears down exactly what `dev up` started (`--all` for every
      lane, `--force` for SIGKILL).

The pieces are still there for focused work on one of them:

<b>Web Apps</b>

- Build and watch for changes: `dev web watch`

<b>Nginx</b>

- `dev nginx` — nginx alone, in the foreground, against a freshly rendered
  config (`dev nginx --port 80 --sudo` for the real front door).

<b>Rust Services</b>

- `dev service auth`
- `dev service chunk`
- `dev service kurji`

All routing — every port, page and proxy — comes from `config/routes.toml`,
rendered into a throwaway nginx prefix by `scripts/nginx.nu`
(`nginx render dev|server|device|stack`, `nginx check` to validate them all).
No nginx config is ever edited in place.

<b>The node</b> (all of them, in one process)

- `dev node` — the `talebox` binary: auth, chunk, kurji, vreji and tavla in
  one process (lanli and progra ride by default via `NODE_FEATURES`;
  samn and zarci are the optional pair, built only with
  `--features samn,zarci`), each still on its own port, plus the web dist on `:4000`.

This is a *packaging* change, not an architecture one. The services are
the same crates, the ports are the ones nginx already proxies to, and
nginx doesn't change; the dev loop keeps the per-service binaries above.
What differs is the environment: one process cannot give five services
one socket, so every name that can still disagree resolves as
`{SERVICE}_{NAME}` first and `{NAME}` second. The bare names in
`config/<svc>/dev.toml` therefore mean exactly what they always
meant; `config/talebox/dev.toml` is the prefixed list. Where the box
*writes* is not among those names: one process has one home
(`TALEBOX_DATA`, `pool/src/home.rs::home`), and every spine, folder, key and
the pool is that home plus a name (`docs/data_dir.md`). `talebox` refuses
to boot if two carried services would bind one socket.

- `build node` — the release artifact: **one file**, web dist baked in
  (`--features embed-web`, so a dev build needs no `web/dist`). Add
  `--target <triple>` to cross-compile, `--features samn,zarci` for the
  two optional slepau (lanli and progra ride by default) — samn's flag forwards to its own `samn/radio`
  (`slepau/samn/Cargo.toml`), so the build that asks for the antenna is
  the only one that compiles `linux-embedded-hal`.
- `talebox --version`, and `GET :4000/version`, say what a node is
  running — with the pool's head/manifest format versions beside it.
- `talebox export --out family.tale`, `verify`, `import`, `drill`,
  `escrow …` — the exit hatch, mounted from `pool::cli`, so `pool …`
  and `talebox …` are one implementation.

Shipping one of these to a node is the release lane — `release publish`,
`release deploy`, and `docs/talebox_release.md`.

For more information, run `commands` or read the `scripts` folder.

<b>The app</b> (Talebox on the desktop and the phone)

A note made on your phone, anywhere, lands home and syncs everywhere. The
app is a Tauri 2 shell around the **same** Svelte bundles the browser gets;
the difference is that all network belongs to the Rust core (`client/`):
writes enter a journal first, always, and online is just a journal that
drains instantly. The browser keeps talking straight to the node — it is
the guest door, online-first, unchanged.

- `app run` — dev up on Linux desktop
- `app build` / `app android`

`app/` is its **own** cargo workspace (excluded from the root one), so no
service's `cargo check` grows GTK/webkit system deps. It needs a toolchain
you have to install once — see `app/readme.md` for exactly what, and for
what's tested versus best-effort. Open items: `app/TO_FIX.md`.

# To build:

## On Linux
- Get build dependencies `apt install ffmpeg nginx`
- Optional preview converters — `kurji` gains a source kind per tool installed,
  with no config: `apt install poppler-utils librsvg2-bin libheif-examples
  libraw-bin imagemagick` (pdf pages, svg renders, heic/avif, camera raw, and
  anything else ImageMagick opens). Missing ones simply answer 400 for that
  kind; see `docs/kurji_planner.md`.
- Optional byte offload — set `MEDIA_XACCEL="/_media/"` for `kurji` and nginx
  serves resolved files itself (`sendfile()` + native ranges) instead of
  streaming them through a Rust task. The other half is the rendered
  `sites/media.internal`, whose aliases have to point at kurji's own two
  folders — `<home>/kurji` and `<home>/cache/kurji`, which `dev up`/`dev nginx`
  render from the lane's home for you; for the other flavors pass
  `nginx render <flavor> --media-dir <path> --media-cache-dir <path>`.
  Without both halves every download is a 404, hence opt-in.
- `dev setup` once on a fresh clone (keys and dirs), then `dev up`.

## For arm
- **aarch64** — the Pi Zero 2 W, Pi 4/5, any Arch Linux ARM box:
  `pacman -S aarch64-linux-gnu-gcc`, `rustup target add aarch64-unknown-linux-gnu`,
  and the linker row is already in `.cargo/config.toml`
  (`[target.aarch64-unknown-linux-gnu]`, the same driver the `cc` crate picks
  for zstd and aws-lc). Then `build node --target aarch64-unknown-linux-gnu
  --features lanli,progra` → `out/bin_node_aarch64-unknown-linux-gnu/talebox`,
  or `release publish --targets "x86_64-unknown-linux-gnu,aarch64-unknown-linux-gnu"`
  for both rows in one head. **A cross row carries no `web-search`**
  (`scripts/release.nu::node_features`): it enables `searxng-rs`, whose
  second TLS stack wants an aarch64 OpenSSL, and Arch's `aarch64-linux-gnu-*`
  family is binutils/gcc/gdb/glibc/headers with none among them — a source
  build of OpenSSL is the road when a cross row must carry it.
- **armv7 (32-bit)** — on arch, install aur cross-compile toolchain `https://aur.archlinux.org/arm-none-linux-gnueabihf-toolchain-bin.git`
- The **one binary** takes the triple, one file per arch — which is what
  the release channel ships:
    - `build web` first — `embed-web` reads `web/dist` at compile time
    - `build node --target armv7-unknown-linux-gnueabihf`
      → `out/bin_node_armv7-unknown-linux-gnueabihf/talebox`
    - `container/talebox.dockerfile` is its image, and
      `release publish --targets …` is how it reaches a node.
---
# Folder overview

## Slepau 🔩

Slepau rust projects.

## Client 📝

The Talebox client core: the wire protocol (shared with every service —
`common::socket` re-exports it), the write journal, the read cache, and the
one connection home. No axum, no server deps: it builds for Android.

## App 📱

The Tauri 2 shell. Its own workspace, consumes `client/` by path.

## Pool 🧰

The sealed, content-addressed pool every durable byte lives in: seal,
heads, scrub and GC, the escrow object, the exit hatch and the release
channels (`docs/talebox_recovery.md`, `docs/talebox_release.md`). Its
CLI is the same code `talebox` mounts.

## Dacru 🗄

The filesystem door: a FUSE mount of your notes, plus `ingest`, `adopt`
and `watch` for folders. A client of the node, never a service
(`docs/dacru.md`, `docs/anchor.md`).

## Tcima 🌧

The network-weather shim the test lanes put in front of a door
(`docs/net_testing.md`).

## Web 🪟

Slepau web projects.

## Config ⚙

Where all environment variables are set for running slepau on development/production.

It also holds project regex. So they can be shared between rust and javascript.

As well as the routing table `routes.toml` — every slepau's port, pages,
websocket and per-lane offsets — and the nginx (an http reverse proxy server)
templates it's rendered against (`nginx/nginx.conf`, `nginx/mime.types`,
`nginx/parts/`). `scripts/nginx.nu` renders them into a disposable prefix
directory; nothing tracked here is written to at runtime.

## Scripts 🗒

Nushell scripts to automate the dev, test, build, app and release lanes.
`commands` is the index.

## Tmp 🧪

Slepau temporary data/cache when running locally for debugging/testing.

## Out 📦

Build artifacts: `build node` writes `out/bin_node[_<target>]/talebox` here.

## Container ⚓

`container/talebox.dockerfile` — the one binary's image.

---

For the svg icons. I've heavily relied on [Bootstrap Icons](https://icons.getbootstrap.com/). Credit goes to them for these.