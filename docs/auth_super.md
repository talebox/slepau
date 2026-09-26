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
ladder (`Member < Admin < Super`) is kept for a reason: could the keeper
do it anyway with a shell on the machine?

## The rule

> Could the keeper do it anyway with a shell on the machine? Then it is
> super's. Is it about who is in the house? Then it is admin's.

- **Super = has the box.** Federation, keys, placement, the box's
  settings, its activity log, its radios; the first super is minted at a TTY,
  never over HTTP (`docs/auth_roles.md`, Decision 3) — a ceiling, not a floor.
- **Admin = runs the people.** Roster, invites, reset links, member
  accounts; the household default claims are not theirs (Decision 5).
- **Reach inside is explicit, never ambient**: an admin may reset a
  member's password and sign in as them; nobody *silently* reads data on
  a cookie. Decision 7 is the logged version.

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

Supers manage each other; `another_active_super` is the top's only guard.

## Decisions

### 1. The token carries `role`, not two bools

`UserClaims` gains `pub role: Role` (`auth::user::Role`, serde lowercase,
default `Member`), `is_admin()`/`is_super()` reading through; `mint` takes
`&User`; `"role"` replaces `"admin" | "super"` in `claim_shape`, `copied()`
and `/auth/user`. Tokens in flight read `member` until re-login — **no
forced revocation.**

### 2. `can()` short-circuits for super only

`can()` becomes `self.role.is_super() || self.caps.contains(cap)`: the
owner of the box holds every grant, an admin holds their role's doors plus
their own caps. `/vreji/safety` and `/auth/status` (`status:read`) leave
the admin, and so does the ambient librarian in kurji.

### 3. The machine doors move to super

Everything in `fed::admin_routes()` (`/fed/invites`, `/fed/invites/{id}`,
`/fed/joins`, `/fed/joins/{id}`, `/fed/joins/{id}/approve`, `/fed/flip`,
`/fed/root/handover`, `/fed/nodes/{name}/pins`) is renamed `super_routes()`
and sits behind `only_supers` with `/settings` and `/users/{id}/reclaim`;
every `assert_admin` on them becomes `assert_super`. They enrol **boxes**,
never people.

- **Wakes and the desk follow.** `post_join` and a red safety screen wake
  `Audience::Supers`; `Registration.admin` becomes `role: String`; a
  non-super's desk keeps `joins` `[]`, `waiting` `0`, no `InviteKind::Node`.

### 4. The bypass in chunk goes

`chunk`'s ownership bypass for a super (`chunks_get_id`, `page_get_id`)
goes; every caller goes through `get_chunk(id, &user)` (Decision 7).

### 5. The box settings, the safety screen and status are super's

`GET/PUT /auth/settings` carries `max_age` and the household default
claims (`Settings`) — box-wide defaults an admin has no business changing
or seeing: the route moves to the super block, `mod_settings`/`settings`
assert super, and the auth Settings page is super-only. Safety and
`/auth/status` stay `status:read`; Decision 2 removes admins.

### 6. vreji stays one super-only service

`/query`, `/series`, `/records` stay behind `only_supers`
(`slepau/vreji/src/serve.rs`) — unchanged, no split by subject.

### 7. Deferred: the footprint door

One vreji door that, asked about a person, gathers their footprint —
chunks, media, tavla conversations, lanli's profile, their space — always
logged as the asker's own act. **Not built**; pinned so Decision 4 could go.

## 8. Which knobs lift — the sorting rule

> Would the keeper change it *after* install, from a phone, and does the
> box keep working — degrading, not dying — at any value? Then it's a
> setting. Is it *where things are* (paths, sockets, keys, folders)? Then
> it's plumbing and stays env. A tuning constant nobody outside a test
> lane touches is code.

| bin | examples (the env name) | goes |
|---|---|---|
| **settings** — household policy | tavla's `UPSTREAM_URL`, `UPSTREAM_SMALL_URL`, `IMAGE_GEN_URL`, `TOOL_WHITELIST`, `SEARCH_ENGINES` and its system prompt; lanli's `UPSTREAM_URL`, `UPSTREAM_SMALL_URL`, `HEAR_URL`/`HEAR_MODEL`/`HEAR_KEY`, `SMALL_MODEL`/`JUDGE_MODEL`/`EMBED_MODEL`, `LOOK_BUDGET`/`JUDGE_BUDGET`/`HEAR_BUDGET`, `SWEEP_SECS`; vreji's `LOG_RETENTION_DAYS`; kurji's `allow_public_post` (a spine row with a CLI and **no HTTP door**) and `CACHE_MAX_BYTES`; the pool's `POOL_SCRUB_EVERY_SECS`; the release channel `TALEBOX_UPDATE`; auth's `max_age` and default claims (already) | the settings page, renamed (§10) |
| **plumbing** — where things are | `*_SOCKET`, the box's own services' `*_URL`, `DB_PATH`, `*_FOLDER`, `K_*`, `POOL_FOLDER`, `POCKET_DIR`, `PAGE_TEMPLATE`, `MEDIA_XACCEL`, `MEDIA_HW_ENCODE`, `TALEBOX_ADDR` (a founding fact, signed into the doc), `POOL_HOUSEHOLD` | env, as now |
| **tuning** — constants with an escape hatch | `UPSTREAM_CONNECT_SECS`/`UPSTREAM_IDLE_SECS`, `MAX_ITERATIONS`, `PROBE_HOST`, `LISTING_CAP`, `BLOB_MAX`, `GROUP_GAP_SECS`/`SINGLE_GAP_SECS`, `SETTLE_SECS`, `MEDIA_HISTORY_WINDOW_SECS`, `PUSH_DEBOUNCE_SECS`, `TALEBOX_UPDATE_SECS`, `TALEBOX_HEAL*` (nobody should turn self-repair off from a phone), `POOL_SEAL_*`, `RATE_LIMIT_FACTOR`, `ARGON2_LIGHT`, `MATRIX_*` | code default, env override, **no UI** |

## 9. One file, one door, one page — the mechanism

**`config/knobs.toml` is the list of what's a setting** — the schema both
sides read. Per knob: `name` (dotted and human, §10), `group`, `kind`,
`default`, one `sentence`, `env` (installer spellings it shadows, in
order) and `options`; **the default is written here and nowhere else**, and
a name not in the table is not a setting.

**`knobs.json` holds the turned values, one file per box** (`KNOBS_PATH`,
default beside the pool: `.tmp/knobs.json` in dev, `node/knobs.json` in
prod), read mtime-checked from disk, no HTTP between services — and
`common::knobs` resolves a row → env, each spelling in `env` order → the
`knobs.toml` default: the phone wins over the installer, and the env names
are installers' aliases; **code reads a setting by knob name**
(`knobs::url("models.big")`).

**Auth is the only writer, and it seals what it writes.** `PUT
/auth/settings` (super, Decision 5) takes one group at a time, writes the
file, and seals it in the pool as the bare `knobs` dataset — placed like
any other, restored from the newest head when the disk has none, the box's
*choices*, so this **amends law 4** (`docs/persistence.md`).

**One store.** Auth's `max_age`/`claims` rows and kurji's
`allow_public_post` row move into `knobs.json` under their new names, a
one-time lift at boot; **`talebox settings [name [value]] [--unset]`** is
the shell's door for a stopped box. **The refusal moves to the turn**:
tavla with no `models.big` answers one sentence — `No model yet — a super
sets one up in Settings.` — and lanli idles; the last outcome per address
lives in `knobs.state.json`, shown on the page — no probe door.

## 10. The settings page — the knobs, by name

Super-only (Decision 5); `Gate` says `This is the super's room.` One
`<details class="slice">` per group, each with its own Save.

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

Kinds are controls, once: `url`, `secs` → `Duration.svelte`, `bytes` →
`Size.svelte`, `count`, `bool`, `one of`, `set of`, `text`, `secret`,
`claims` → §11. Every control shows **three states** — default (greyed),
the installer's env value, a turned row (`×` back) — and a `…`-titled knob
draws attached to the row above. Left in env: `TALEBOX_HEAL`.

## 11. Claims — every claim is a control, nothing is typed

One **`Claims.svelte`**, rendered from **`config/claims.toml`** —
`claim_shape` lifted into a table both sides read. **Every claim the box
reads has its own control; there is no key box, no value box, no "Add".**

| claim | control | who turns it |
|---|---|---|
| `media_limit` | `Size.svelte`, `Duration.svelte`'s sibling: `no limit · 1 GB · 5 GB · 20 GB · 100 GB` and a box that takes `12gb`; shown with `bytes_to_pretty`, stored as the u64 kurji reads (the `media_limit` check at `kurji/src/ends.rs`'s upload door) | admin / super |
| `tools` — **new** | the assistant's tools, one toggle each, **within the box's ceiling** (`assistant.tools`, §10): a tool the box has off shows disabled, `off for the whole box`. Absent means the box's list; the first toggle off writes the explicit list — the same *empty means all* the box's own knob has. tavla's `allowed()` (`tools/mod.rs:145-151`) reads it as a second filter: box ∩ person. `execute` is never here (§10: `assistant.shell`, and a super's turn). **A person's, never a household default** (`everyone = false` in the table): the box's knob is the one tools list on the settings page — two lists of the same thirteen toggles on one screen is how a keeper turns the wrong one. | admin / super, per person |
| `caps` | one toggle per known grant, with its sentence — `status:read` *sees the safety screen*, `lanli:read` *reads the librarian's facts*, `lanli:file` *files as the librarian* (`auth/src/lib.rs:32-56`). A service account's bread and butter; on a person they're rare and the section says so. **A person's too** (`everyone = false`): a grant handed to everyone — including whoever is invited next — is a door left open, not a default. | admin / super, per person |
| `birthday`, `photo` | theirs, on Account (`Account.svelte:60-66`) — shown read-only as `their own` | the member |
| `user`, `role`, `iat`, `exp` | never shown; refused **by name** at the door, not "ours and get overwritten" | the box |
| anything else already on a record | shown as it is, in `code`, with `×` — removable, never addable from a screen. The map stays open for *services* (`lib.rs:60-62`): a service that reads a new claim adds it to `claims.toml` with a sentence and a control, and that is the contract. | — |

`tools` is a claim, not caps: a tool defaults to *yes* and is taken away,
a grant to *no*. `assistant.tools`'s `options` in `knobs.toml` and
`tools`'s in `claims.toml` are one registry, held equal by the audit test.

Layering is visible: greyed `everyone gets this` (the household's), `set
for nina` with `×` back to it, or the resting word; the household page is
titled **Everyone gets**, not `Claims: 3`. It offers only `home` and
`media_limit` (`everyone = false` on `tools` and `caps`, `claims.js`'s
`for_everyone`), and a leftover default can be taken off — un-setting the
last claim drops the row. Summaries are sentences; invites carry the
control too; Account shows the member theirs read-only.

## 12. Pick a dataset, don't type one

The universe is finite and the box knows it: the pool's heads, plus every
spine dataset a slepau seals (`auth`, `chunk`, `media`, `zarci`), minus
`knobs` (§9 — a pen on another box's choices means nothing). Names are
bare — which box holds a pen is the record's `write` — and **`DocView.known:
Vec<String>`** (`slepau/auth/src/fed.rs`) is that list.

- **Flip**: `Dataset` is a `<select>` over the server's bare names.
- **Pins**: `Add a pin` opens the same select over what's *not yet* in
  that node's list; `closure` becomes a toggle reading `and what it
  reaches` (default on).

## 13. Who sees what — the visibility table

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

The whole family page is super's. "Admins see nothing they cannot act on"
applies to the map too: Home's family strip is the admin's view of the
boxes, and the desk's house line (`N boxes · epoch E`) is a fact, not a door.
