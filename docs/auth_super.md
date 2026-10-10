# Auth — super has the box (decisions)

> **Status: Parts 1 and 2 decided 2026-09-08 and executed** — the `can()`
> short-circuit (`slepau/auth/src/lib.rs`), the knobs file, and the
> settings/claims pages are in the tree (swept 2026-09-26 at c79826f0). Successor to `docs/auth_roles.md`, which folded sites
> away and left three standings. Part 1 says what the two upper standings
> are *for*, and re-gates the doors that got it wrong. Part 2 is the UI:
> how the box shows claims, roles and what each standing sees, and the one
> settings store.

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
never people. (`/fed/address` joined them later — the address card, §10: the
click there is a doc signature like the rest, so it is on the same rung.)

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
> setting. Is it *where things are* (sockets, keys, folders)? Then it's
> plumbing — env for a socket or a door, and the box's **home** for every
> path and key (`docs/data_dir.md`). A tuning constant nobody outside a
> test lane touches is code.

| bin | examples (the env name) | goes |
|---|---|---|
| **settings** — household policy | tavla's `TOOL_WHITELIST`, `SEARCH_ENGINES` and its system prompt; lanli's `LOOK_BUDGET`/`JUDGE_BUDGET`/`HEAR_BUDGET`, `SWEEP_SECS`; vreji's `LOG_RETENTION_DAYS`; kurji's `allow_public_post` (a spine row with a CLI and **no HTTP door**) and `CACHE_MAX_BYTES`; the pool's `POOL_SCRUB_EVERY_SECS`; the release channel `TALEBOX_UPDATE`; auth's `max_age` and default claims (already) | the settings page, renamed (§10) |
| **the model endpoints** — `UPSTREAM_URL`, `UPSTREAM_SMALL_URL`, `JUDGE_MODEL`, `SMALL_MODEL`, `EMBED_MODEL`, `HEAR_URL`/`HEAR_MODEL`/`HEAR_KEY`, `IMAGE_GEN_URL`, the `TIER2_*`/`TIER4_*` old spellings | not a knob apiece any more: a **row** in `models.catalogue`, which the six bindings pick from (§10). The spellings themselves were deleted with the inference that read them — a box fed by them has no models until the keeper picks rows |
| **plumbing** — where things are | `*_SOCKET`, the box's own services' `*_URL`, `PAGE_TEMPLATE`, `MEDIA_XACCEL`, `MEDIA_HW_ENCODE`, `POOL_HOUSEHOLD` | env, as now — a **path** is not a name any more, it is the box's home plus one (`docs/data_dir.md`) |
| **`TALEBOX_ADDR`** — where this box says it can be reached | read at boot, never a knob: it names the box's own front door and its reach card, but the line every peer dials is the record's `at` — signed, and changed from the settings page's address card (the one card there that is *not* a knob, §10) | env (boot), the record (peers) |
| **tuning** — constants with an escape hatch | `UPSTREAM_CONNECT_SECS`/`UPSTREAM_IDLE_SECS`, `MAX_ITERATIONS`, `PROBE_HOST`, `LISTING_CAP`, `BLOB_MAX`, `GROUP_GAP_SECS`/`SINGLE_GAP_SECS`, `SETTLE_SECS`, `MEDIA_HISTORY_WINDOW_SECS`, `PUSH_DEBOUNCE_SECS`, `TALEBOX_UPDATE_SECS`, `TALEBOX_HEAL*` (nobody should turn self-repair off from a phone), `POOL_SEAL_*`, `RATE_LIMIT_FACTOR`, `ARGON2_LIGHT`, `MATRIX_*` | code default, env override, **no UI** |

## 9. One file, one door, one page — the mechanism

**`config/knobs.toml` is the list of what's a setting** — the schema both
sides read. Per knob: `name` (dotted and human, §10), `group`, `kind`,
`default`, one `sentence`, `env` (installer spellings it shadows, in
order) and `options`; **the default is written here and nowhere else**, and
a name not in the table is not a setting.

**`knobs.json` holds the turned values, one file per box**
(`common::knobs::path`, the home's own `<home>/knobs.json`: `.tmp/dev` in
the dev lane, `node/` beside the binary in a release), read mtime-checked
from disk, no HTTP between services — and
`common::knobs` resolves a row → env, each spelling in `env` order → the
`knobs.toml` default: the phone wins over the installer, and the env names
are installers' aliases; **code reads a setting by knob name**
(`knobs::secs("signin.lasts")`) — and the models through one reader,
`common::models::ask`, so the settings page and every service that asks a
model cannot disagree about which row answers.

**Auth is the only writer, and it seals what it writes.** `PUT
/auth/settings` (super, Decision 5) takes one group at a time, writes the
file, and seals it in the pool as the bare `knobs` dataset — placed like
any other, restored from the newest head when the disk has none, the box's
*choices*, so this **amends law 4** (`docs/persistence.md`).

**One store.** Auth's `max_age`/`claims` and kurji's
`allow_public_post` live in `knobs.json` under their new names;
**`talebox settings [name [value]] [--unset]`** is
the shell's door for a stopped box. **The refusal moves to the turn**:
tavla with no model answers one sentence — `No model yet — a super
sets one up in Settings.` — and lanli idles; the last outcome per **binding**
lives in `knobs.state.json` (`models.thinking`, `models.judge`, …), shown
under the binding that dialled — no probe door.

## 10. The settings page — the knobs, by name

Super-only (Decision 5); `Gate` says `This is the super's room.` One
`<details class="slice">` per group, each with its own Save.

| knob | was | kind | default | on the page |
|---|---|---|---|---|
| **Sign-ins** | | | | |
| `signin.lasts` | `max_age` | secs | the binary's | `Duration.svelte` over `LOGIN_AGES`, as now |
| **Everyone gets** | | | | |
| `everyone.claims` | `claims` | claims | none | the claims control (§11), in its household voice — `home` and `media_limit`; `tools` and `caps` are a person's (§11) |
| **Models** — one list of what the box may ask, and which row does what | | | | |
| `models.catalogue` | *(new)* | catalogue: rows of `{name, url, key?, caps}` | empty | the list editor: add/edit/remove a row, `caps` as chips over the box's own vocabulary, an optional **write-only** key (`set` / `not set`) |
| `models.thinking` · `models.quick` · `models.judge` | *(new)* | binding to a row, `text>text` | empty | a dropdown over the catalogue's rows; **empty means the thinking row**. `thinking` is every chat turn, `quick` is `gen_image`'s prompt rewrite, `judge` is the librarian's judge |
| `models.embed` | *(new)* | binding, `text>embedding` | empty | dropdown; the librarian's words→numbers |
| `models.hear` | *(new)* | binding, `audio>text` | empty | dropdown; where speech becomes words |
| `models.draw` | *(new)* | binding, `text>image` | empty | dropdown; `gen_image` draws through it |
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
| **This house** | | | | |
| `household.zone` | *(new)* | zone | **the machine's own** (`TZ`, `/etc/localtime`) | a `<select>` over the names this box was built with — `common::household::zones`, the tz database with its aliases dropped, its first row the shipped default, *This machine's own zone*, and its groups the names' own regions. The list is the box's and never the table's, because the box is what has to *honour* a name; an alias in force (`US/Eastern`, off an installer's env) keeps a row of its own rather than being dropped by the next Save |

Kinds are controls, once: `text`, `text_long`, `secs` → `Duration.svelte`, `bytes`
→ `Size.svelte`, `count`, `bool`, `one of`, `set of`, `claims` → §11,
`zone` → a `<select>` over `common::household::zones` (the list is the box's,
never the table's — see the row above),
`catalogue` → `Catalogue.svelte` (the list editor) and `binding` → a `<select>`
over the catalogue's rows, a row that can't do the job drawn disabled with the
cap it lacks — `embedder — no text->image`, the chips' own spelling. A kind the
page has no control for draws **that fact** rather than a control that lies:
today `secret` (the door's and the CLI's; a model's key rides inside its
catalogue row) and `retention` (the pool's own grammar, no row in the table).

**A value the kind can't hold is refused, at every door that takes typing.**
`common::knobs::holds` is the one rule — a `secs` knob takes a number of seconds
and not the string `1d` — and both of them ask it: the settings page
(`auth::knobs::save`) and the stopped box's CLI (`talebox::settings`), which
used to write the row straight into the file, where it read as zero while the
page printed `undefined`. A row a head or a family register carries is *not*
asked, on purpose: it came through a door that did, and a restore must not be
blocked by a row this box would never write.

**A knob is a title, a control, and its sentence on hover.** No badges, no
`×`, and no paragraph: what is in force is what the control shows, and the one
line a keeper needs about a setting — why it exists, what empty means — is its
`sentence` from `config/knobs.toml`, drawn as the title's tooltip. Nothing on
the page takes a value away: an empty list is every row taken off the list, an
empty secret is `Clear it`, and the door's own `null` (*the row goes*) is what
the claims band sends when its last claim goes. The one word of bookkeeping
left is **unsaved**, on the band's own line — with the band's digest, the only
place a band says what it holds. Left in env: `TALEBOX_HEAL`.

**The Models band has two halves, and the page says so.** First the list: one
**grid** under one legend, so name, address, key and caps read down the page
as well as across and a model is a line rather than a form — the caps are
chips over the box's vocabulary, each one **saying its cap** (`text->text`,
`image->text`, `text->image`, `text->embedding`, `audio->text`) with the
sentence that explains it on hover, off ones drawn as quiet as text — and the
**key is folded to a word** (`set` / `not set`) until the row somebody is
about to write into opens its field. Then *Which one does what*: one row per
job, the job's name left, the model it asks right, the sentence that explains
it under the model it is about. Five models and six jobs are a screen.

### The address card — the one thing on the page that is not a knob

The page's doctrine is that nothing on it knows a knob by name. The
**Where peers dial this box** card (`Address.svelte`) is the deliberate
exception, and it is deliberately not a row in the table: the address is not
a local preference, it is a line in the root-signed record every peer dials
(`docs/family_directory.md`). It draws as **one `<details class="slice">` row,
the row the knob bands wear** — a bold title, the address in force as the dim
line, the reason it is not a knob on the summary's tooltip — and behind the
marker there is only the work: one text line, a server `dry_run`
(`POST /auth/fed/address`) that reads what the record would keep and refuses
by name what it can't, and a `Confirm` that restates *this is a signature, not
a save* — a new epoch, and every peer takes it. Signing the same address twice
signs no epoch at all.

`TALEBOX_ADDR` stays env, read at boot: it is what this box says about itself
on its reach card. When the two disagree the record wins for peers, and the
card says so and what to do about it (set `TALEBOX_ADDR`, restart).

### The models, in one table

**`models.catalogue` is the list** — `{name, url, key?, caps}`, one row per
endpoint, and the row's `name` is what the box asks it by (the `model` field
of an OpenAI-shaped request). `caps` may name only the `[[cap]]` vocabulary
at the top of `config/knobs.toml` (`text>text`, `image>text`, `text>image`,
`text>embedding`, `audio>text`, `text>audio`), which is also where the chips'
words come from: a chip says the cap with an arrow (`text->text`,
`models.js::cap_said`) and keeps the box's `sentence` for its tooltip, so the
page and the box's own refusals name one thing one way. A token nobody
declared is refused at the door with a sentence. `text>audio` is the one cap
no job asks for yet — nothing in the box speaks — so it is a capacity the box
knows and a chip can show, and a binding will arrive when a job needs one.
(The playground's own audio room, `/play/audio`, dials a TTS endpoint straight
from the page and asks no row for it.)

**A binding holds a row's name**, and **an empty binding means the thinking
row**. `caps` is the whole promise: a binding whose row can't do the job
answers with a sentence where the ask happened (`household-big can't draw
pictures — pick a model that can, under Models.`), never a quiet fall-back to
a different endpoint; a box with no such model at all is the ordinary refusal
each caller already said (`No model yet…`, `gen_image`'s own). An attachment
rides the same rule: a turn carrying a picture needs the thinking row to
carry `image>text` too, and when it doesn't, the picture rides as a link.

**The old knobs are gone, and the trade is the point.** `models.big`,
`models.small`, `models.embed_name`, `models.transcriber` (`_name`, `_key`),
`models.images` and `models.vision` left the table with the inference that read
them (`common::models::inferred`) — and with them every installer spelling they
aliased (`UPSTREAM_URL` ×2, `JUDGE_MODEL`, `SMALL_MODEL`, `EMBED_MODEL`,
`HEAR_URL`/`HEAR_MODEL`/`HEAR_KEY`, `IMAGE_GEN_URL`, the `TIER2_*`/`TIER4_*`
old names) stopped resolving. So **a box that was fed by those spellings has no
models at all until the keeper picks rows under Models**: every job idles and
says so in its own words, and nothing is invented behind their back.

**A written list is the keeper's, even empty.** `cat_in` reads the rows under
`models.catalogue` and there is nothing underneath: five rows, one, or none is
the answer, and taking every row off is a keeper saying *no models* — a state
the page can draw and the box can hold.

**The librarian is on the bindings** — `slepau/kurji/src/derive/pass.rs`
(the loop is a kurji task since stage 3; the crate that holds the contracts is
`slepau/lanli/`), `PassEnv::from_env`, as tavla already was: `models.judge` is the judgments'
address and model name, `models.quick` the looks and reads, `models.hear` the
listens (its name and its key), and `models.embed` is the embedding row — its
**name** is the vector sidecar's identity, while its **address** is what
`/v1/embeddings` is dialled at, which used to be the judge's box wearing the
embedding model's name. `Asked::None` is the ordinary *no model, no problem*
those jobs always had; `Asked::Refused` is a keeper's mis-set binding, and lanli
records it under the binding's own name (`knobs::record`) so the outcome lands
beside the dropdown that caused it rather than idling in silence.

## 11. Claims — every claim is a control, nothing is typed

One **`Claims.svelte`**, rendered from **`config/claims.toml`** —
`claim_shape` lifted into a table both sides read. **Every claim the box
reads has its own control; there is no key box, no value box, no "Add".**

| claim | control | who turns it |
|---|---|---|
| `media_limit` | `Size.svelte`, `Duration.svelte`'s sibling: `no limit · 1 GB · 5 GB · 20 GB · 100 GB` and a box that takes `12gb`; shown with `bytes_to_pretty`, stored as the u64 kurji reads (the `media_limit` check at `kurji/src/ends.rs`'s upload door) | admin / super |
| `tools` — **new** | the assistant's tools, one toggle each, **within the box's ceiling** (`assistant.tools`, §10): a tool the box has off shows disabled, `off for the whole box`. Absent means the box's list; the first toggle off writes the explicit list — the same *empty means all* the box's own knob has. tavla's `allowed()` (`tools/mod.rs:145-151`) reads it as a second filter: box ∩ person. `execute` is never here (§10: `assistant.shell`, and a super's turn). **A person's, never a household default** (`everyone = false` in the table): the box's knob is the one tools list on the settings page — two lists of the same thirteen toggles on one screen is how a keeper turns the wrong one. | admin / super, per person |
| `style` — **new** | one toggle per **picture style** — today `woman`: the NSFW LoRAs, the sensual rewrite and the POV / *looking sensually at the camera* touches in `gen_image` (`tools/gen_image.rs`, `ADULT_STYLE_WOMAN`). **The model is offered the style only where the person holds it**: `tools::get_tool_definitions` builds the schema per asker and strips both the enum member and the sentence that sells it (*always use woman for a female figure* — the trick is deliberate, the owner's ruling), and `gen_image::run` asks the same question again before the LoRAs, with a line in the progress when it takes the style away. The claim's `options` and tavla's `ADULT_STYLE_*` names are one list, held equal by the audit test. **And a 1:1's alone**: the grant's second half is the room — `tools::Asker::may_style` reads both facts, and `alone` is `Room::members` read once at the door (`proxy.rs`, the same fact the pen's own rule reads), so the model in a chat with other people in it is never offered the style either. A picture a style draws lands in everybody's log, and *the capability is the person's, not the room's* (the owner's ask, 2026-10-04). **The keeper's alone** (`who = "super"`): an admin may not change it on anybody, and may not put it on an invite either (`claims::keeper_only_change`, read by both doors that write a claims map — and only a *change* is refused, so an admin saving a page that already carries the grant sends it back untouched and nothing moves). | **a super**, per person |
| `caps` | one toggle per known grant, with its sentence — `status:read` *sees the safety screen* (`auth/src/lib.rs:32-53`). A service account's bread and butter; on a person they're rare and the section says so. **A person's too** (`everyone = false`): a grant handed to everyone — including whoever is invited next — is a door left open, not a default. (`lanli:read`, the librarian's read-everything grant, retired with the listener — the loop is a kurji task and reads its own store in process, `slepau/kurji/src/derive/`.) | admin / super, per person |
| `birthday`, `photo` | theirs, on Account (`Account.svelte:75-76`) — shown read-only as `their own` | the member |
| `user`, `role`, `iat`, `exp` | never shown; refused **by name** at the door, not "ours and get overwritten" | the box |
| anything else already on a record | shown as it is, in `code`, with `×` — removable, never addable from a screen. The map stays open for *services* (`lib.rs:81`): a service that reads a new claim adds it to `claims.toml` with a sentence and a control, and that is the contract. | — |

`tools` is a claim, not caps: a tool defaults to *yes* and is taken away,
a grant to *no*. `assistant.tools`'s `options` in `knobs.toml` and
`tools`'s in `claims.toml` are one registry, held equal by the audit test.
`style` is the `caps` shape and not the `tools` one — nothing turned means
nothing granted, so a person nobody has handed it to is never offered the
style at all — and it is the one claim an *asker's surroundings* narrow: the
grant is honoured in a chat of their own with her, and nowhere else.

Layering is visible: greyed `everyone gets this` (the household's), `set
for nina` with `×` back to it, or the resting word; the household page is
titled **Everyone gets**, not `Claims: 3`. It offers only `home` and
`media_limit` (`everyone = false` on `tools`, `caps` and `style`, `claims.js`'s
`for_everyone`), and a leftover default can be taken off — un-setting the
last claim drops the row. Summaries are sentences; invites carry the
control too; Account shows the member theirs read-only.

**Both facts a row needs ride the answers the screens already ask for.**
`auth::claims::WithClaims` puts `claims_everyone` (the household's) and
`claims_ceiling` (the box's own lists — today `assistant.tools`) on the users,
invites, sessions and settings answers; every mount passes them on
(`Users.svelte`, `Invites.svelte` ×2, `Account.svelte`, and the settings page's
`Knob.svelte` for the household one). Without them a person's row could not say
`everyone gets this`, and a tool the box has turned off would be offered on a
record as if it worked — a promise nothing keeps. **The page computes neither**:
the box said it, on the same answer as the table.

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
| identity tag (`Identity.svelte:99`, `Account.svelte:284`) | none | `admin` | `super` |
| Desk bands | — | Invites (people links), the house line | + Waiting (joins), node invites |
| Desk doors (`Desk.svelte:264-267`) | — | People, Invites | + Federation, Settings |
| `/fed` page | — | — | map, inventory, woken devices, every ceremony |
| `/settings` | — | — | ✓ |
| a person's record | own Account | claims, sessions, reset, on members | + on admins and supers, role |
| Account | photo, birthday, the families this install holds, the box's road, **their allowances** read-only | → | → |

The whole family page is super's. "Admins see nothing they cannot act on"
applies to the map too: Home's family strip is the admin's view of the
boxes, and the desk's house line (`N boxes · epoch E`) is a fact, not a door.

**Woken devices** rides the same page as a read of its own: `GET /auth/fed/wake`
(`ends::fed::get_wake`) answers the keeper with one row per device registered
to be woken — who, their role, the device's short name, when it first
enrolled and when it was last heard from — so a silent phone is diagnosable
without a shell on the box. It reads auth's DB, not `push.json`, and its row
has no endpoint field at all: the capability URL a wake dials belongs in the
box's own home and nowhere a screen can see it (`docs/notifications.md`). The
gate is `get_joins`'s — `assert_super` at the DB.
