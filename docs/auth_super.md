# Auth — super has the box (decisions)

> **Status: Parts 1 and 2 decided 2026-09-08 and executed** — the `can()`
> short-circuit (`slepau/auth/src/lib.rs:219`), the knobs file, and the
> settings/claims pages are in the tree (swept 2026-09-26 at c79826f0). Successor to `docs/auth_roles.md`, which folded sites
> away and left three standings. Part 1 says what the two upper standings
> are *for*, and re-gates the doors that got it wrong. Part 2 is the UI:
> how the box shows claims, roles and what each standing sees, and the
> settings lift. Every path:line below was verified against the tree on
> 2026-09-08.

The one-line version: **super has the box, admin runs the people.** The
same ladder the code has today (`Member < Admin < Super`), kept for a
stated reason instead of as seniority — and once the reason is stated,
six doors turn out to be on the wrong rung.

## The rule

> Could the keeper do it anyway with a shell on the machine? Then it is
> super's. Is it about who is in the house? Then it is admin's.

- **Super = has the box.** Federation, keys, placement, the box's
  settings, its activity log, its radios. The tree already believes this:
  `old_pass: None` exists only for "the `reset_pass` bin (possession of
  the machine is the credential)" (`slepau/auth/src/db/mod.rs:170-172`),
  and the first super is minted at a TTY, never over HTTP
  (`auth_roles.md`, Decision 3).
- **Admin = runs the people.** The roster, invites, reset links, member
  accounts, household default claims are *not* theirs (Decision 5 below).
- **Reach inside is explicit, never ambient.** An admin may reset a
  member's password and sign in as them (that is the help desk); a super
  may do that to anyone. Nobody *silently* reads anybody's data on a
  cookie. The one place that happens today goes (Decision 6); the
  deliberate, logged version lands in vreji later.
- **Super's rule is a ceiling, not a floor**: super may hold nothing the
  shell doesn't already grant, and need not expose everything it does.

Rejected: a guardian/supervision edge between people, and framing the two
roles as "domains" (see the log at the end).

## Who can do what

| can | member | admin | super |
|---|---|---|---|
| own account, sessions, devices, the apps | ✓ | ✓ | ✓ |
| see the roster — names and faces (`GET /auth/fed`) | ✓ | ✓ | ✓ |
| people list with operational detail (`/auth/users`) | | ✓ | ✓ |
| invite a person, revoke a link, mint a reset link | | ✓ | ✓ |
| create / edit / deactivate / delete a **member** | | ✓ | ✓ |
| reset a member's password, revoke their sessions | | ✓ | ✓ |
| service accounts and their caps | | ✓ | ✓ |
| kurji `breakdown` | | ✓ | ✓ |
| all of the above on an **admin** or another **super** | | | ✓ |
| change anyone's role (last-super invariant holds) | | | ✓ |
| reclaim a departed name | | | ✓ |
| box settings — `max_age` **and** default claims | | | ✓ |
| node invites, joins, approve (boxes) | | | ✓ |
| `/fed/flip`, root handover, pins | | | ✓ |
| the family page itself (`/app/auth/fed`) — map, inventory, ceremonies | | | ✓ |
| safety screen, `/auth/status`, vreji, samn, lasna | | | ✓ |
| reach inside a person's data (explicit, logged — *later*, in vreji) | | members | anyone |

Supers manage each other; the last-super invariant
(`another_active_super`, `db/mod.rs:143`) is the only guard at the top,
exactly as today. `assert_may_manage` (`db/mod.rs:127-137`) already
implements this table's people half and **does not change** — only its
doc-comment does.

## Decisions

### 1. The token carries `role`, not two bools

`UserClaims` has `admin: bool` and `_super: bool` (`lib.rs:166-169`),
`mint` takes `is_admin, is_super` (`ends/mod.rs:84-90`, called at
`:217-223`) and filters the literal keys `"admin"`/`"super"` out of the
copied claims (`:104-106`); `claim_shape` lists them (`lib.rs:118`).

Becomes: `pub role: Role` on `UserClaims` (`auth::user::Role`,
`serde(rename_all = "lowercase")`, default `Member`), with
`is_admin()`/`is_super()` reading through to it. `mint` takes `&User` and
writes `role`; `"role"` replaces `"admin" | "super"` in `claim_shape` (a
string, one of the three) and in `copied()`. `/auth/user` answers with it;
the web reads `claims.role`. Tokens in flight read as `member` until the
person logs in again — **no forced revocation, on purpose.**

### 2. `can()` short-circuits for super only

`lib.rs:247-249` is `self.admin || self._super || self.caps.contains(cap)`.
Becomes `self.role.is_super() || self.caps.contains(cap)`. The owner of
the box holds every grant; an admin holds their role's doors plus their
own caps. Consequences, all intended:

- `/vreji/safety` and `/auth/status` (`status:read`) are the super's and
  the status account's, not the admins' (Decision 5).
- an admin is no longer an ambient librarian in kurji
  (`kurji/src/librarian.rs`, `is_librarian`) — reach-inside is explicit.

### 3. The machine doors move to super

Everything in `fed::admin_routes()` (`ends/fed.rs:74-84`): `/fed/invites`
GET/POST, `/fed/invites/{id}` DELETE, `/fed/joins`, `/fed/joins/{id}`
DELETE, `/fed/joins/{id}/approve`, `/fed/flip`, `/fed/root/handover`,
`/fed/nodes/{name}/pins`. They enrol and place **boxes**; a person never
passes through them (people arrive via `/auth/invites`, redeem lands them
logged in, nothing is "approved").

- `serve.rs:122-162` is one block behind `only_admins`. Split it: a
  super block behind `only_supers` holding `fed::admin_routes()` (rename
  to `super_routes()`), `/settings` (Decision 5) and
  `/users/{id}/reclaim`; the admin block keeps the rest.
- Every `assert_admin` in `db/node.rs` (`new_node_invite:145`,
  `get_node_invites:199`, `del_node_invite:212`, `get_joins:279`,
  `get_join:286`, `del_join:304`, and the approve/pins paths) becomes
  `assert_super`, so the DB refuses an admin even off HTTP.
- **Wakes follow.** `post_join` wakes `Audience::Admins` (`ends/fed.rs:214`)
  and a red safety screen does too (`vreji/src/pulse.rs:221-225`). Both
  become `Audience::Supers`. `common/src/push.rs`: `Registration.admin`
  (`:90-99`) becomes `role: String` (`common` cannot see `auth::Role`;
  auth writes the row at `db/mod.rs:356-364` from `user.role`);
  `Audience` (`:106-113`) gains `Supers`; `pick` (`:180-189`) and
  `deliver`'s counters (`:259-262`) read the string. `Admins` stays for
  anything that later needs it; nothing uses it after this change.
- **The desk follows.** `get_desk` (`ends/desk.rs:75-101`) stays admin,
  but for a non-super `joins` is `[]`, `waiting` is `0`, and `invites`
  drops `InviteKind::Node` (`get_all_invites`, `db/invite.rs:402`) — the
  same "a count this caller may not have is a zero" that `get_doc`
  already applies (`ends/fed.rs:117-131`). Nothing an admin cannot act on
  is shown to them.

### 4. The bypass in chunk goes

`chunk/src/ends.rs:59` and `:155` skip the ownership check for a super on
`chunks_get_id` and `page_get_id`. Delete both branches; every caller
goes through `get_chunk(id, &user)`. `get_chunk_` stays only if something
else uses it. The deliberate version is Decision 7.

### 5. The box settings, the safety screen and status are super's

`GET/PUT /auth/settings` (`serve.rs:147-150`, `ends/admin.rs:203-219`,
`mod_settings` `db/mod.rs:458` with `assert_admin`) carry `max_age` and
the household default claims (`Settings`, `db/mod.rs:83-92`). Both halves
are box-wide defaults an admin has no business changing or seeing: the
route moves to the super block, `mod_settings`/`settings` assert super,
and the auth app's Settings page is super-only.

`/vreji/safety` (`vreji/src/serve.rs:71-75`) and `/auth/status`
(`ends/admin.rs:140-146`) keep their `status:read` gate; Decision 2 is
what removes admins from them. The Home safety strip (`Safety.svelte`)
renders nothing on a refusal already, so admins simply stop seeing it.

### 6. vreji stays one super-only service

`/query`, `/series`, `/records` behind `only_supers`
(`vreji/src/serve.rs:66-70`) — unchanged. No split by subject.

### 7. Deferred: the footprint door

The explicit "reach inside": one door in vreji that, asked about a
person, gathers their footprint — chunks, media, tavla conversations,
lanli's profile of them, how much space they use — and shows it in one
friendly place. Admins may ask it about members, supers about anyone;
every ask is logged as the asker's own act. Not in this doc's steps; the
shape is pinned here so the bypass can go now without losing the need.

## Work — file by file

**Step 1 — `role` in the token (auth, then every reader).**
- `slepau/auth/src/lib.rs`: `UserClaims.role`, `is_admin()`/`is_super()`,
  `can()` (Decision 2), `claim_shape` row.
- `slepau/auth/src/ends/mod.rs`: `mint` signature and `copied()`; the
  `login` call.
- `slepau/auth/src/validate/flow.rs:13-40`: `only_supers`/`only_admins`
  read `role`.
- `slepau/auth/src/db/mod.rs:356-364`: the push row; `common/src/push.rs`
  as in Decision 3.
- Readers outside auth: `slepau/chunk/src/ends.rs:59,155` (Decision 4
  removes them); `slepau/kurji/src/ends.rs:685` (`breakdown`, stays admin);
  `slepau/tavla/src/tools/mod.rs:145-159`, `proxy.rs:343-367,1188-1198`,
  `engine/context.rs:52-61` — rename the carried bool here; the gate
  itself moves to super in Part 2 (§10, `assistant.shell`).
- Web: `web/common/stores/user.ts:31-39` (`user_assert_admin/super`),
  `web/common/comps/Identity.svelte:133`, `web/apps/auth/Account.svelte:176`,
  `Home.svelte:34-38,158,168`, `Users.svelte:26-28`, `Settings.svelte:65`
  and `Users.svelte:437` ("`user`, `admin` and `super` are ours" → "`user`
  and `role`"), `web/apps/talebox/Home.svelte:96`, `Safety.svelte:36-37`.
- Tests: `validate/tests.rs` (`mint_verify_round_trip:156`,
  `caps_round_trip:191`, `admins_and_supers_can_anything:224` → supers
  only), `db/tests.rs:1062-1069` (push row), `common/src/push.rs` tests
  (`:356-364, 381-388, 452-455, 497-500`), `kurji/src/ends.rs:2274-2278`,
  `kurji/src/librarian.rs:621-625` (an admin is *not* the librarian now),
  `vreji/src/safety.rs:1435` (a super is served, an admin is not).
- `slepau/auth/src/db/data.rs:90-94` (`OldAdmin._super`) is the **DB**
  migration from the pre-role savefile — it stays.

**Step 2 — the machine doors and settings (Decisions 3, 5).**
- `slepau/auth/src/serve.rs:122-162` split; `ends/fed.rs` header
  comment (`:6-9`) and `admin_routes` → `super_routes`;
  `ends/desk.rs:75-101`; every `assert_admin` in `db/node.rs`;
  `db/mod.rs:458` and `ends/admin.rs:203-219`; `ends/fed.rs:214` and
  `vreji/src/pulse.rs:223` wake supers.
- Tests: `ends/fed/tests.rs` (`app()` at `:105-108` mounts behind
  `only_supers`; `ceremonies` at `:185` gains "an admin is refused too";
  the fixture `john12` is already `Role::Super`, `:92`);
  `ends/desk/tests.rs` (`:25-28` mount; `every_admin_sees_the_houses_links`
  at `:170` — bob is `Role::Admin` and now sees no joins and no node
  links); `slepau/talebox/tests/it/join_ceremony.rs:34-42` and
  `notify.rs:197-203` mint with the boxes' first-boot cookie, which is a
  super's — verify, then leave.
- Web: `web/apps/auth` — the whole `/fed` route, Settings and reclaim
  behind `am_super` (§13); the desk hides its joins band, its node links
  and the Federation and Settings doors for admins; the role blurb in
  `Users.svelte:355-375` says the table above ("A super has the box:
  boxes, keys, settings, the activity log").

**Step 3 — the bypass (Decision 4).** `slepau/chunk/src/ends.rs`, its
tests, and the doc-comment that justified it.

**Docs to touch:** `docs/ui/auth.md` (the access matrix, `:178-196`:
`/app/auth/…` ceremonies and settings move to the super column),
`docs/ui/vreji.md` ("Who gets in" `:60-64` and the gate row `:555`:
`CAP_STATUS_READ` is the status account's, not admins'), `docs/testing.md`
(safety row `:92`: "status account and super served"),
`docs/notifications.md` (`@admins` → `@supers` for the join and the red
wake, `:92-93, :148-153, :177-179, :192`), `docs/auth_roles.md` Decision
2's table (`:107`: ceremonies are super's; point here).

Each step compiles and tests alone (`agent check`, `agent test auth`,
`agent test common`, `agent test chunk`, `agent test vreji`,
`agent test kurji`); commit per step. Nothing here touches federation
behaviour, so the fed lanes are not needed.

---

# Part 2 — the UI: settings, claims, and who sees what

> **Decided 2026-09-08; executed — the steps below are the plan as
> written.** Four calls were open for an afternoon — one store or three,
> the family page for admins, tools per person, sealing the knobs — and
> are made below and in the log.

Three things are wrong on the screens today, and they're one thing:
**the box makes a person type what it already knows.** A dataset is
typed into a `<datalist>` whose suggestions Android puts in the keyboard's
word strip (`Flip.svelte:94-103`), or into a bare text box
(`Pins.svelte:144-149`). A claim is typed as JSON, quotes and all, into a
key/value grid, and a *new* claim is made by typing its name into a dashed
box and blurring (`Settings.svelte:68-105`, `Users.svelte:427-538`,
`Invites.svelte:116-126,210-216`). And a handful of the box's real
settings — where its models are, what the assistant may do, how long the
log is kept — aren't on any screen: they're env, frozen at first use.

The rule for all of it: **pick, don't type; sentences, not JSON; one
control per shape, used everywhere that shape appears.**

## 8. Which knobs lift — the sorting rule

> Would the keeper change it *after* install, from a phone, and does the
> box keep working — degrading, not dying — at any value? Then it's a
> setting. Is it *where things are* (paths, sockets, keys, folders)? Then
> it's plumbing and stays env. Is it a tuning constant nobody outside a
> test lane touches? Then it's code.

| bin | examples (today's env name) | goes |
|---|---|---|
| **settings** — household policy | tavla `UPSTREAM_URL`, `UPSTREAM_SMALL_URL`, `IMAGE_GEN_URL`, `TOOL_WHITELIST`, `SEARCH_ENGINES` (`tavla/src/config.rs:151-171`) and its system prompt — a file on the box, or the built-in that says *You are Lyra… you run on Tarak* (`proxy.rs:57-100`); lanli `UPSTREAM_URL`, `UPSTREAM_SMALL_URL`, `HEAR_URL`/`HEAR_MODEL`/`HEAR_KEY`, `SMALL_MODEL`/`JUDGE_MODEL`/`EMBED_MODEL`, `LOOK_BUDGET`/`JUDGE_BUDGET`/`HEAR_BUDGET`, `SWEEP_SECS` (`lanli/src/pass.rs:210-236`, `sweep.rs`'s `SWEEP_EVERY`); vreji `LOG_RETENTION_DAYS` (`vreji/src/serve.rs:47-50`); kurji `allow_public_post` (a spine row with a CLI and **no HTTP door**, now the knob `media.guest_posts` — `kurji/src/lib.rs`'s `guest_posts`, read at `ends.rs`'s upload door), `CACHE_MAX_BYTES`; pool `POOL_SCRUB_EVERY_SECS`; the release channel `TALEBOX_UPDATE` (`talebox/src/update.rs`'s `channel`, asked once a tick — `off` is the default and the loop is always there, so a phone can turn it on); auth `max_age`, default claims (already) | the settings page, renamed (§10) |
| **plumbing** — where things are | `*_SOCKET`, `*_URL` of the box's own services, `DB_PATH`, `*_FOLDER`, `K_*`, `POOL_FOLDER`, `POCKET_DIR`, `PAGE_TEMPLATE`, `MEDIA_XACCEL`, `MEDIA_HW_ENCODE` (which encoder the hardware has), `TALEBOX_ADDR` (a founding fact, signed into the doc), `POOL_HOUSEHOLD` | env, as now |
| **tuning** — constants with an escape hatch | `UPSTREAM_CONNECT_SECS`/`UPSTREAM_IDLE_SECS`, `MAX_ITERATIONS`, `PROBE_HOST`, `LISTING_CAP`, `BLOB_MAX`, `GROUP_GAP_SECS`/`SINGLE_GAP_SECS`, `SETTLE_SECS`, `MEDIA_HISTORY_WINDOW_SECS`, `PUSH_DEBOUNCE_SECS`, `TALEBOX_UPDATE_SECS`, `TALEBOX_HEAL*` (nobody should turn self-repair off from a phone), `POOL_SEAL_*`, `RATE_LIMIT_FACTOR`, `ARGON2_LIGHT`, `MATRIX_*` | code default, env override, **no UI** |

Two observations that shape the mechanism:

- **The model addresses are one household fact read by two services.**
  `config/talebox/dev.toml` sets `TAVLA_UPSTREAM_URL` and
  `LANLI_UPSTREAM_URL` to the same box, twice. A settings page that asks
  "where is your big model?" twice is a page that will be answered
  differently by accident. So settings are grouped by **what they are
  about**, not by which slepau reads them.
- **Every service already reads its env through one helper** —
  `tavla::config::var` (`config.rs:15`), lanli's `crate::var`,
  `Conf::var` for the rest (`common/src/conf.rs:125-127`) — so the read
  sites are few, findable, and mostly in one `from_env` per service. The
  lift is a rename at each, not a hunt.

## 9. One file, one door, one page — the mechanism

**`config/knobs.toml` is the list of what's a setting** — the schema both
sides read, the way `config/regex.toml` already crosses Rust and JS. Per
knob: `name` (dotted and human, §10), `group`, `kind`, `default`, one
`sentence`, `env` (the installer spellings it shadows, in order —
`["TAVLA_UPSTREAM_URL", "LANLI_UPSTREAM_URL", "UPSTREAM_URL"]`), and
`options` where the kind has a fixed set. **The default is written here
and nowhere else.** A name not in the table is not a setting — plumbing
stays env, through `Conf::var`, untouched.

**`knobs.json` holds the turned values, one file per box** (`KNOBS_PATH`,
default beside the pool: `.tmp/knobs.json` in dev, `node/knobs.json` in
prod). Every service on the box reads it the way it reads `keys/` — a fact
on the disk, mtime-checked, no HTTP between services for config, and both
lanes (one binary, separate processes) read the same file.
`common::knobs::get(name)` resolves:

```
knobs.json row  →  env, each spelling in `env` order  →  knobs.toml default
```

A row beats env, so the phone wins over what the installer shipped; *back
to default* drops the row and the env is what's underneath (law 4: a knob
is a row only while it's turned). **Code reads a setting by its knob
name** — `knobs::url("models.big")`, `knobs::secs("storage.log_keep")` —
never by env spelling; the env names live on only as installers' aliases
in `config/*/*.toml`. Listed knobs that sit on a `lazy_static`/`OnceLock`
today are read at the moment of use instead: tavla's `CONFIG`
(`config.rs:222-225`) and `system_prompt()` (`proxy.rs:89-100`) per turn
— a few strings beside an LLM call — lanli's `PassEnv::from_env` per
sweep (`pass.rs:211`), vreji's retention per upkeep (already 2-hourly),
and the update loop per tick (today it never spawns when `TALEBOX_UPDATE`
is unset, `update.rs:59,301`; it spawns always and asks the knob).

**Auth is the only writer, and it seals what it writes.** `PUT
/auth/settings` (super, Decision 5) takes one group at a time — a phone
saving the models doesn't clobber the sign-ins — writes the file, and
seals it as its own dataset in the pool: `knobs`, bare, a few hundred
bytes, placed like any other. It is box-local because the snapshot is
signed by the box whose choices they are, which the pool accepts on the
signer's own key; the record can spell the same thing as
`[datasets.knobs] write = "<box>"`, but the seal and the restore do not
wait on one. A box restored from a head comes back with
its choices: at boot auth materializes the file from the newest head when
the disk has none. This **amends law 4** (`docs/persistence.md`): knobs
are neither policy nor data — they're the box's *choices*, and choices
survive a restore. §12's picker leaves `knobs` out: a pen on another
box's choices means nothing.

**One store.** Auth's `max_age`/`claims` config rows (`db/spine.rs:74-96`)
and kurji's `allow_public_post` row (`kurji/src/db/mod.rs`'s `allow_public_post`) move
into `knobs.json` under their new names; a one-time lift at boot carries a
turned row over and drops it, the way
`an_old_savefiles_settings_are_lifted_once_and_survive_a_reboot` lifted the
savefile's. `talebox spine <svc> config` keeps only the core's bookkeeping
rows; **`talebox settings [name [value]] [--unset]`** is the shell's door
to `knobs.json`, for a stopped box — a running one is turned from the
page.

**The refusal moves to the turn.** tavla with no `models.big` answers a
chat with one sentence — `No model yet — a super sets one up in Settings.`
— and boots fine, as today; lanli idles, as today. **The page reports
what happened, not a fresh ping:** each service records the last outcome
against each address it dialled (`answered 3 min ago` / `refused:
connection reset, 2 h ago` / `never tried`) into `knobs.json`'s sibling
`knobs.state.json` (theirs to write, never sealed), and the page shows
that line under the field. No probe door, nothing to SSRF, and the answer
is about the box's real traffic.

Rejected: **knobs as auth's spine config rows** — every other service
would need auth's redb or an HTTP door, and the spine's export
deliberately never carries them (`the_data_blob_never_carries_the_settings`),
so sealing them there reverses that law for one service. **Auth serves
settings over HTTP and services poll it** — a runtime dependency on auth
for tavla and lanli that nothing else has, and the dev lane's separate
processes make it a real one. **Each service its own door, the page fans
out** — five stores, five doors, and the model address typed twice.
**Settings on the placement doc** — federation-wide and signed; a model
address is a LAN fact. **Per-service override rows** (`TAVLA_…` over the
bare knob) — a split nobody has asked for; when one is needed it is a new
knob with its own sentence. **Leaving the file outside the pool** — the
keeper who set eight things up on a Sunday should not do it again after a
restore.

## 10. The settings page — the knobs, by name

Super-only (Decision 5); `Gate` says `This is the super's room.` One
`<details class="slice">` per group, each with its own Save; the summary
line is the current value as a sentence, never a count. Knobs are named
for what they mean, grouped by what they're about — the env spelling is
the installer's, and appears nowhere on the page.

| knob | was | kind | default | on the page |
|---|---|---|---|---|
| **Sign-ins** | | | | |
| `signin.lasts` | `max_age` | secs | the binary's | `Duration.svelte` over `LOGIN_AGES`, as now |
| **Everyone gets** | | | | |
| `everyone.claims` | `claims` | claims | none | the claims control (§11), in its household voice — `home` and `media_limit`; `tools` and `caps` are a person's (§11) |
| **Models** — one household fact, read by tavla *and* lanli | | | | |
| `models.big` · `models.big_name` | `UPSTREAM_URL` ×2 · `JUDGE_MODEL` | url · text | none · `household-big` | one card per model: address, name, the last-outcome line |
| `models.small` · `models.small_name` | `UPSTREAM_SMALL_URL` ×2 · `SMALL_MODEL` | url · text | none · `household-small` | same card |
| `models.embed_name` | `EMBED_MODEL` | text | `household-embed` | on the big model's card |
| `models.transcriber` · `_name` · `_key` | `HEAR_URL` · `HEAR_MODEL` · `HEAR_KEY` | url · text · secret | none | same card; the key is write-only, shown as `set` / `not set` |
| `models.images` | `IMAGE_GEN_URL` | url | none | same card |
| `models.vision` | *(new)* | bool | off | the `…sees pictures` toggle, drawn attached per the `…` rule: on, an attached picture goes along as a part; off, it is a link the model talks about |
| **Assistant** | | | | |
| `assistant.name` | baked into the prompt (`Lyra`) | text | `Lyra` | one field; the built-in prompt names the assistant from here and the box from the doc's `me` — not `Tarak` |
| `assistant.house_rules` | `data/system_prompt.md` | text, long | empty | a textarea; **appended** to the built-in prompt, so the built-in's Tools section stays true as tools change |
| `assistant.context` | *(new)* | count | 150000 | a box in tokens — zero means no wall, and the refusal lands before the pen is taken |
| `assistant.tools` | `TOOL_WHITELIST` | set of `options` — the tool registry (`tools/mod.rs` `TOOLS`), each with a sentence | all | one toggle per tool, every one on; `execute` is not in this list |
| `assistant.shell` | `execute` named in the whitelist | bool | off | apart from the tools, behind a `Confirm` — *a shell on this box, in the assistant's hands*; even on, the tool exists only for a **super's** turn: a shell is super's (Part 1), so tavla's carried `admin` bool (`tools/mod.rs:145-159`) becomes `is_super()` |
| `assistant.search_engines` | `SEARCH_ENGINES` | set of `options` | duckduckgo, brave, wikipedia | chips |
| **Librarian** | | | | |
| `librarian.looks_per_sweep` · `judgments_per_sweep` · `listens_per_sweep` | `LOOK_BUDGET` · `JUDGE_BUDGET` · `HEAR_BUDGET` | count | 64 · 8 · 32 | presets, a box for an odd number |
| `librarian.sweep_every` | `SWEEP_SECS` | secs | 5 min | `Duration` presets |
| **Media** | | | | |
| `media.guest_posts` | `allow_public_post` (CLI only) | bool | off | one toggle: *May guests post media?* |
| `media.cache_max` | `CACHE_MAX_BYTES` | bytes | the binary's | `Size` presets |
| **Storage** — the pool and the log | | | | |
| `storage.log_keep` | `LOG_RETENTION_DAYS` | secs | forever | `forever · 90 d · 1 y`, a box |
| `storage.scrub_every` | `POOL_SCRUB_EVERY_SECS` | secs | 1 d | `daily · weekly` |
| **Updates** | | | | |
| `updates.channel` | `TALEBOX_UPDATE` | one of `off · stable · canary` | off | three chips; the sentence says what canary means |

Kinds are controls, once: `url` a field with the outcome line, `secs` →
`Duration.svelte`, `bytes` → `Size.svelte` (its sibling), `count` the same
shape, `bool` a toggle, `one of` chips, `set of` a toggle per option,
`text` a field or a textarea, `secret` write-only, `claims` → §11. Nothing
on the page is a string somebody has to know the grammar of.

Every control shows **three states**: the default (greyed, the word
`default`), the installer's env value (`from the box's config`), a turned
row (`set here`, with `×` back to default). Nobody has to remember whether
they changed something. The one exception is the claims knob, which draws
no head of its own: its group's title already says **Everyone gets**, each
claim inside carries its own origin and its own `×`, and a second `default`
tag over the whole map reads like a control and turns nothing. A knob whose
title starts with `…` (`…called`, `…key`, `…and keep`) is a continuation
of the row above it and draws attached — which is what makes a model one
card rather than three rows.

Left in env on purpose: `TALEBOX_HEAL` — a phone should never be able to
turn self-repair off. Not in the table because nothing reads them yet, but
the table has room: quiet hours for wakes, a household language for the
transcriber, guest pages for chunk.

## 11. Claims — every claim is a control, nothing is typed

The same editor lives three times (`Settings.svelte`, `Users.svelte`,
`Invites.svelte` twice as "Capabilities") and has drifted: only `Users`
got a picker for one of them. Becomes **one `Claims.svelte`**, rendered from
**`config/claims.toml`** — `claim_shape` (`auth/src/lib.rs:115-147`)
lifted into a table both sides read: name, kind, sentence, who sets it,
`options` where there's a fixed set. **Every claim the box reads is in the
table and has its own control; there is no key box, no value box, no
"Add".** A person's page simply shows every control, each in its resting
state — `no limit`, every tool on, every grant off — and
the record's map only gains a key where a control was turned.

| claim | control | who turns it |
|---|---|---|
| `media_limit` | `Size.svelte`, `Duration.svelte`'s sibling: `no limit · 1 GB · 5 GB · 20 GB · 100 GB` and a box that takes `12gb`; shown with `bytes_to_pretty`, stored as the u64 kurji reads (the `media_limit` check at `kurji/src/ends.rs`'s upload door) | admin / super |
| `tools` — **new** | the assistant's tools, one toggle each, **within the box's ceiling** (`assistant.tools`, §10): a tool the box has off shows disabled, `off for the whole box`. Absent means the box's list; the first toggle off writes the explicit list — the same *empty means all* the box's own knob has. tavla's `allowed()` (`tools/mod.rs:145-151`) reads it as a second filter: box ∩ person. `execute` is never here (§10: `assistant.shell`, and a super's turn). **A person's, never a household default** (`everyone = false` in the table): the box's knob is the one tools list on the settings page — two lists of the same thirteen toggles on one screen is how a keeper turns the wrong one. | admin / super, per person |
| `caps` | one toggle per known grant, with its sentence — `status:read` *sees the safety screen*, `lanli:read` *reads the librarian's facts*, `lanli:file` *files as the librarian* (`auth/src/lib.rs:32-56`). A service account's bread and butter; on a person they're rare and the section says so. **A person's too** (`everyone = false`): a grant handed to everyone — including whoever is invited next — is a door left open, not a default. | admin / super, per person |
| `birthday`, `photo` | theirs, on Account (`Account.svelte:60-66`) — shown read-only as `their own` | the member |
| `user`, `role`, `iat`, `exp` | never shown; refused **by name** at the door, not "ours and get overwritten" | the box |
| anything else already on a record | shown as it is, in `code`, with `×` — removable, never addable from a screen. The map stays open for *services* (`lib.rs:60-62`): a service that reads a new claim adds it to `claims.toml` with a sentence and a control, and that is the contract. | — |

Why `tools` is a claim and not `tavla:tool:<name>` caps, though
`CAP_STATUS_READ`'s comment promised it (`lib.rs:32-34`): a grant defaults
to *no* and `can()` short-circuits to *yes* for a super; a tool defaults to
*yes* for everyone and is taken away. Two shapes, two defaults — forcing
one through the other makes the toggles lie. The comment gets rewritten.

The rest of the control:

- **Layering is visible.** Each control shows where its value comes from:
  greyed `everyone gets this` (the household's, §10 `everyone.claims`),
  `set for nina` with `×` back to the household's, or nothing set anywhere
  and the resting word. The household page is titled **Everyone gets**,
  not `Household claims: 3`. An admin sees the defaults *through* a
  person — not a leak, they ride in every member's token anyway.
- **The household page offers only what makes sense as everyone's** —
  `home` and `media_limit`. The table says which (`everyone = false` on
  `tools` and `caps`, `claims.js`'s `for_everyone`); a row a box already
  holds is still drawn there, so a leftover default can be taken off — and
  un-setting the last claim drops the knob's row (`mod_knobs` turns an
  emptied map into *back to default*, since the page has no knob-level `×`).
- **The summary is a sentence**: `5 GB of media · home lusab · no web
  search` instead of `Claims: 3`. `code` keeps the word `claims` for
  whoever reads the docs.
- **Invites carry it too.** `new_invite` already takes `claims`
  (`Invites.svelte:32-40`), so a kid is invited *with* a 2 GB limit and no
  `web_search`; the service account's `Capabilities` box becomes the same
  grants toggles.
- **Account shows the member theirs, read-only**: `You have 5 GB of media
  (1.2 used) · your assistant has no web search.`
  Today the limit is only visible as `∞`/a number in kurji's header
  (`web/apps/kurji/Index.svelte:122`).
- **One list of tools, two files that name it**: `assistant.tools`'s
  `options` in `knobs.toml` and `tools`'s in `claims.toml` are the same
  registry; the audit test holds all three (the two TOMLs and tavla's
  `TOOLS`) equal, so a new tool that forgets a sentence fails the build,
  not the keeper.

Rejected: **a typed key/value row, even with a kind toggle** — a string
editor with a costume; a claim nobody reads has no control because it has
no meaning. **`other…` for an unknown grant** — same. **A per-service
schema door** (`GET /<svc>/claims`) and **`GET /auth/schema`** — one more
request on a 2/s door the Users page already hits twice; the TOML bakes in
at build.

## 12. Pick a dataset, don't type one

Diagnosis first, because it wasn't CSS: **Android Chrome renders a
`<datalist>`'s options in the keyboard's suggestion strip**, not as a
dropdown. That is where the `Move a pen` suggestions went. `Pins` is worse
— a bare `<input placeholder="lusab/chunk">`.

The universe is finite and the box knows it: the pool's heads, plus
every spine dataset a slepau seals (`auth`, `chunk`, `media`, `zarci`),
minus `knobs` (§9 — a pen on another box's choices means nothing). Names
are bare — which box holds a pen is the record's `write`, never something
a name says. **`DocView.known: Vec<String>`** is that list
(`auth/src/fed.rs`); `datasets` stays exceptions only, which is right for
the "pens moved" list and useless for a picker. The web computes nothing.

- **Flip**: `Dataset` is a `<select>` over the server's bare names. Android
  renders a native select as a bottom-sheet picker, which is the right
  thing. `Give the pen to` stays a select; the plan stays the server's.
- **Pins**: `Add a pin` opens the same select over what's *not yet* in
  that node's list, and the row lands valid. `closure` — a checkbox with a
  jargon word — becomes a toggle that reads `and what it reaches`
  (default on; the hint paragraph stays).
- `Users.svelte`'s `home` select already does this for nodes; `optgroup`
  by household there too, once the doc view carries it.

Rejected: keeping a text path for a dataset the doc doesn't know —
`PinView::of` already calls that pin incomplete (`fed.rs:1392-1403`);
offering it is offering a mistake.

## 13. Who sees what — the visibility table

After Part 1 and Part 2, one word per standing everywhere (`member ·
admin · super` — `Home.svelte:158` still says `super admin`/`user`), and:

| surface | member | admin | super |
|---|---|---|---|
| gears on Home (`registry.js:26-36,79-85` `requires`) | apps | + auth | + vreji |
| identity tag (`Identity.svelte:133`, `Account.svelte:176`) | none | `admin` | `super` |
| Desk bands | — | Invites (people links), the house line | + Waiting (joins), node invites |
| Desk doors (`Desk.svelte:264-267`) | — | People, Invites | + Federation, Settings |
| `/fed` page | — | — | map, inventory, every ceremony |
| `/settings` | — | — | ✓ |
| a person's record | own Account | claims, sessions, reset, on members | + on admins and supers, role |
| Account | photo, birthday, **their allowances** read-only | → | → |

The whole family page is super's — one gate, no half-page. "Admins see
nothing they cannot act on" applies to the map too: Home's family strip
is the admin's view of the boxes, and the house line on the desk keeps
saying `N boxes · epoch E` because that's a fact, not a door. The tag word
and the gears follow `role` (Step 1).

## Work — Part 2, file by file

**Step 4 — datasets (§12).** Smallest and self-contained; ships first.
`auth/src/fed.rs` `DocView.known` (pool heads ∪ nodes × sealing services,
minus `knobs`); `Flip.svelte`, `Pins.svelte` selects; `docs/ui/auth.md`
"Move a pen" and "Pins". Tests: `fed.rs` view tests gain `known`.

**Step 5 — the knobs (§9, §10).** `config/knobs.toml`; `common::knobs`
(`get`/`url`/`secs`/`bytes`/`count`/`flag`, the mtime-checked file, the
`env` aliases; `Conf::var` untouched); the read sites move to knob names
— tavla `config.rs:151-171` and `proxy.rs:89-100` (un-frozen, per turn;
`assistant.name` and the doc's `me` into the built-in prompt,
`house_rules` appended), lanli `pass.rs:210-236`, `sweep.rs:80`, vreji
`serve.rs:47-50`, kurji `lib.rs:54` and `ends.rs:979`, `common/src/init/
backup.rs` (the `storage.scrub_every` knob), `talebox/src/update.rs`
(the loop always spawns, asks `updates.channel` each tick); tavla's
`execute` gate to `is_super()` and `assistant.shell` (`tools/mod.rs:
145-159`); last-outcome writes into `knobs.state.json` from tavla's proxy
and lanli's pass. Auth: `GET/PUT /auth/settings` becomes the schema plus
groups (`ends/admin.rs:203-219`), writes the file, seals the bare `knobs`
dataset
(a small sealer beside `spine_backup_service`, `common/src/init/backup.rs`),
materializes at boot from the newest head; the one-time lift of
`max_age`/`claims` out of the spine rows (`db/spine.rs:74-96`) and of
kurji's `allow_public_post` (`kurji/src/db/spine.rs:304,320`);
`talebox settings` beside `spine … config` (`talebox/src/spine.rs:190-228`).
Web: `Settings.svelte` rendered from the schema, one slice per group,
`Size.svelte` and `parse_bytes` beside `parse_seconds`
(`web/common/utils/utils.js:77`). Tests: auth's `settings_*` tests move to
the file (`db/spine.rs:812-942`, `db/tests.rs:528-538`); tavla's tool tests
(`admin` → super, the shell knob); an audit in
`slepau/talebox/tests/it/config_audit.rs` that every `knobs.toml` name has
a reader and no listed alias is still read through `Conf::var`/`env::var`,
and that `assistant.tools`'s `options` equal tavla's `TOOLS`. Docs:
`docs/persistence.md` law 4 (knobs are choices; sealed as bare `knobs`),
`config/*/dev.toml` comments ("the installer's default — turned in
Settings").

**Step 6 — the claims control (§11).** `config/claims.toml`;
`auth/src/lib.rs` `claim_shape` reads it and `UserClaims` gains `tools`;
the door refuses `user|role|iat|exp` by name (`db/modify.rs:147-161`);
tavla's `allowed()` takes the person's `tools` (box ∩ person);
`web/apps/auth/Claims.svelte` mounted in `Settings.svelte` (as `Everyone
gets`), `Users.svelte`, `Invites.svelte` (both places), `Account.svelte`
read-only. Tests: `claim_shape` from the table (`validate/tests.rs`,
`db/tests.rs:624-680`); tavla `tools` filter; the audit grows: every `CAP_*`
const is a `caps` option, `claims.toml`'s `tools` options equal
`knobs.toml`'s. Docs: `docs/ui/auth.md` "Users", "Invites", "Account";
`lib.rs:32-34`'s comment (tools are a claim, not caps).

Each step compiles and tests alone; commit per step. The fed lanes are
not needed — nothing here touches the wire; the `knobs` dataset rides the
same seal path every other dataset does.

## Decisions log

- **One ladder, two jobs**: super has the box, admin runs the people;
  containment kept because the keeper is also a parent. (Rejected:
  "domains, not tiers" as the frame — it split the same tier along a
  third axis and left `assert_may_manage` unjustified.)
- **No guardian/supervision edge**: kids' limits are plain claims
  (`media_limit`); nobody is "watched". (Rejected: `guardian: <user>` —
  a relationship claim keyed by name, which name reclaim would silently
  transfer, and a visibility model nobody wanted.)
- **Reach-inside is explicit**: chunk's cookie bypass goes now; the logged
  footprint door comes later in vreji. (Rejected: keeping the bypass
  because a shell could read the disk anyway — a shell is a ceremony, a
  cookie is not.)
- **`role` replaces the two bools**; old tokens read as member until
  re-login. (Rejected: dual-reading both shapes for one TTL.)
- **`can()` short-circuits for super only**: a grant is a grant, and the
  owner of the box holds them all; an admin holds exactly theirs.
- **Admins see nothing they cannot act on**: joins, node invites, safety,
  settings all leave the admin's screens rather than turning read-only.
- **Settings are super's whole**, not split by field: both halves are
  box-wide defaults.
- **Pick, don't type** (Part 2): datasets, claims and settings are
  controls over what the box already knows; `<datalist>` goes. (Rejected:
  a text path for a dataset the doc doesn't know.)
- **Knobs are one file, sealed**: `knobs.json`, auth the only writer,
  the bare `knobs` dataset in the pool; the box's choices survive a restore — law 4
  amended. (Rejected: auth's spine rows, whose export never carries them;
  per-service doors; services polling auth; leaving the file outside the
  pool.)
- **Knobs have human names** — `models.big`, not `UPSTREAM_URL`; env
  spellings live on only as installers' aliases. (Rejected: per-service
  override rows.)
- **Settings group by what they're about**, not by slepau: the model
  address is asked once and read by two services.
- **Every claim is a control; nothing is typed** — no key box, no value
  box, no Add; the map stays open for services, not for keyboards.
  (Rejected: a typed key/value row with a kind toggle; `other…` grants.)
- **Tools are a claim, not caps**: a tool defaults to yes and is taken
  away, a grant defaults to no; box ∩ person; `execute` is
  `assistant.shell` and a super's turn. (Rejected: `tavla:tool:<name>`
  caps, as `lib.rs:32-34` once promised.)
- **The whole family page is super's**; Home's family strip is the
  admin's view of the boxes.
- **The refusal is at the turn, the outcome is on the page** — no probe
  door.
