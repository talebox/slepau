# Auth — people, roles, and the one door (decisions)

> **Status: executed, 2026-08-28.** The fold, the role field, the
> first-boot super, the login page and the desk all landed; the DB
> migration is `slepau/auth/src/db/data.rs` (version 1, collisions refuse the
> boot). The "Ground truth" section below describes the code as it *was*
> — kept as the record of why.

This is the session `docs/ui/plan.md` parked ("login's open questions,
parked for their own session"), widened to the question under it: is the
site, and the user→site distinction, earning its keep? Answer below: no.
This doc pins the model that replaces it, and closes the edges the old
one left open — registration, promotion, deletion, the last super.

The one-line version: **a box is a household, a household has one list
of people, and a person's role is a field, not a second record.** The
first super is made at the terminal, at first boot, alongside the
passphrase ceremony — after that, every account enters through an
invite.

## Ground truth — what the code says today

Auth was built to authenticate *any* app: sites, host→site routing,
per-site user pools, admins owning sites, a `super` bool on admins.
The product outgrew it. What an audit of the tree finds:

- **A site never made it into a token.** `UserClaims` carries
  `user, admin, super, caps, home, photo, birthday, media_limit` — no
  site, and the audience is the literal `"talebox"`. No other slepau
  has ever heard of a site. Two sites each holding a "bob" mint the
  same `user: bob`, and chunk/kurji/vreji key by username — so the
  isolation sites imply **does not exist**. Login-time namespace,
  tenancy cosplay.
- **`/auth/register` is public, forever.** The first-ever call mints
  the super admin plus a "Default Site" bound to host `"any"` (the
  catch-all every real deployment uses); every later call creates a
  member on whatever the Host header resolves to. The login app ships
  an open Register tab.
- **Admins and members are disjoint record types**
  (`DBAuth.admins` vs `Site.users`), so an admin structurally cannot
  be a member, and "make bob an admin" has no answer — only "create a
  second bob with a new password", which every other slepau then
  treats as the same person.
- The edges found open, each verified in code:
  1. `del_admin` allows deleting yourself, the last super, the last
     admin — and once `admins.is_empty()`, the *next stranger to hit
     `/register` becomes super*. The bootstrap re-arms.
  2. Deletion never revokes: a deleted member's tokens verify until
     exp (up to 7d), and their watermark *leaves* `revocations()`, so
     a republish can reactivate previously-revoked, unexpired tokens.
  3. Username re-use is data inheritance: delete "bob", a stranger
     registers "bob", inherits bob's chunks and media.
  4. Demotion and `active: false` don't revoke either — the old
     token's `admin`/`super` claims ride until TTL.
  5. Admins cannot change their own password: `/auth/reset` always
     resolves the *site member* of that name, `AdminSet` has no pass,
     `db.reset(site: None)` is unreachable over HTTP.
  6. `Site.allow_admin` is documented, defaulted, never enforced, and
     not even settable. Dead.
  7. The Reset tab sends `pass_old`; the endpoint reads `old_pass`.
     Non-supers always get `AuthError`; a super's reset silently skips
     the old-password check. And the person who *forgot* a password
     can't use a tab that demands it — while `InviteKind::Reset`
     already exists and nothing on `/login` points at it.

## Decision 1 — sites are gone

One user map per box. The two things a site genuinely provided become
box-level settings; everything else it carried was weight.

| the site had | it becomes |
|---|---|
| `users` | `DBAuth.users` — the one map |
| `max_age` | one box setting |
| `claims` (household `home`, default `media_limit`) | box default claims, layered under the user's exactly as site claims are today |
| `hosts`, `host_to_site_id`, `"any"` | deleted — which door you walked through is nginx's business (`config/routes.toml`), never identity's |
| `allow_admin` | deleted (it was already dead) |
| `admin.sites` (delegated ownership) | deleted — a household has one admin set |

What this deliberately gives up: two *unrelated* user pools behind one
box. We don't have that today either — we have shared identity and
shared data wearing separate login lists, which is worse than nothing.
If the generic-IdP ambition ever becomes real, it needs per-audience
tokens and a standard protocol, and half-kept sites buy nothing toward
either; the honest interim shape is a second instance (the one binary
makes that cheap). **Multi-tenancy in this system is the household,
and it lives on the placement doc** — one tenancy mechanism, the real
one.

## Decision 2 — one record, four standings

```rust
struct User {
    user: String,           // the person, across every slepau
    pass: ...,
    role: Role,             // Member | Admin | Super
    active: bool,
    claims: BTreeMap<..>,   // caps, home, photo, media_limit — unchanged
    revoked_at, sessions, devices,  // unchanged
}
```

| standing | is | may |
|---|---|---|
| guest | no record | read public chunks/media; redeem an invite |
| member | `Role::Member` | their own account, sessions, devices; the apps |
| admin | `Role::Admin` | the desk: users, invites, reset links |
| super | `Role::Super` | + the box: roles, ceremonies, settings, vreji |
| service | a member whose claims carry `caps` | exactly its grants — unchanged, no second user type |

- `caps` stay orthogonal to role, exactly as built: a capability is a
  grant, a role is a standing. **Superseded by `docs/auth_super.md`,
  Decision 2**: `UserClaims::can` short-circuits for a super only —
  the owner of the box holds every grant because a shell on the
  machine opens the same doors, while an admin holds exactly the ones
  somebody wrote down. And the federation ceremonies moved with it:
  they enrol *boxes*, so they are the keeper's, not the desk's.
- Tokens keep carrying the standing decided at login — since
  `docs/auth_super.md` Decision 1 as one `role` word rather than two
  bools; the serde shape follows the existing skip-if-default pattern
  (`style.md`,
  debug/release serialization).
- The username is the person, across both the old namespaces and every
  slepau. One map makes uniqueness the key constraint it always should
  have been.
- The "as admin?" checkbox dies with the second namespace: one name,
  one password, the record says what you are.

## Decision 3 — registration: the terminal mints the first super

**The first super is created during `talebox` first boot**
(`slepau/talebox/src/first_boot.rs`), in the same ceremony that prints
the recovery passphrase — the box's owner is standing at a terminal
answering questions already; who they are is one of the questions.

- **New household** path: after the placement doc and before (or with)
  the escrow ceremony — prompt a username and password (existing
  `REGEX_*` rules), write the super into auth's DB. Same TTY rule as
  the escrow: non-interactive refuses with instructions rather than
  minting an account nobody named.
- **Already set up** path: the gate checks the invariant like it
  checks every other — *a box that serves has a super*. A box set up
  by hand (`TALEBOX_FIRST_BOOT=0` days) that has none gets the same
  prompt on its next interactive boot.
- **Join** path: mints **no** super. A joiner is a node of an existing
  household; the household's people live where auth's pen is. This is
  already the system's shape — `refresh.rs` fences minting on the pen
  ("a box that lost auth's pen mints nothing") — and auth's mutating
  doors (register, invite redeem, user creation) meet the same fence:
  refused on a penless box, told where the pen went, like every other
  dataset write.

`/auth/register` keeps exactly one arm: **while the user map is
empty**. On the talebox binary that arm is unreachable — the gate has
always run first — so it exists for the standalone dev/e2e lanes
(fresh `.tmp` DBs, `web/e2e/core.test.js`) and costs production
nothing, *because of the invariant in Decision 4: the last super can
never be deleted, so an empty map can only mean a genuinely unclaimed
box.* Every call after the first refuses with the truth: *"Ask for an
invite link."*

The login app loses the Register tab. The invite landing
(`Invite.svelte` — peek greets you by name, redeem lands you logged
in) is the whole story of becoming a member, exactly as
[the plan](talebox_plan.md) promised ("an invite link creates a member
end-to-end with no admin touching a password").

## Decision 4 — promotion is a field flip, demotion is a revocation

- `role` is changed by a super, on the one endpoint that edits a user.
  Member ↔ Admin ↔ Super, no record moves, no second password, the
  person keeps their claims, devices, and data — because they were
  always one person.
- **Every demotion revokes** (role down, `active: false`, or caps
  shrinking on a service): the role rides the token, so the token must
  die with the standing. Promotion may simply wait for the next login.
- **The last-super invariant**: no operation — delete, demote,
  deactivate, by anyone including themselves — may leave the box
  without an active super. Today's guard only covers self-demotion;
  the invariant covers the map. This is also what disarms the
  `/register` bootstrap re-arm forever.

## Decision 5 — deletion is a revocation plus a tombstone

- Delete revokes first (watermark published, sockets closed, devices
  cleared — the existing `revoked()` pair), then removes.
- A small `departed: BTreeMap<String, u64>` (name → deleted-at second)
  merges into `revocations()`, prunable after `TOKEN_MAX_AGE_CAP` —
  closing the reactivation hole where deletion *removed* a watermark.
- **A departed name is not reusable** — not by invite, not by an
  admin — unless a super explicitly reassigns it, confirming they know
  the name's data (chunks, media, vreji lines) is inherited by the new
  holder. Data itself is untouched: auth deleting an account and the
  household deleting a person's *tale* are different acts, and the
  second one is export-then-delete, outside auth.
- Deletion writes `auth_user_del` to vreji (actor = the admin,
  subject = the departed), like `auth_revoke` already does.

## Decision 6 — the small fixes that fall out

| fix | where |
|---|---|
| `pass_old` → `old_pass` (the Reset tab has been broken for non-supers) | `web/apps/login/Login.svelte` |
| self-reset always requires the old password — even for supers; resetting *others* without it stays on the admin endpoint where it belongs (`mod_user.pass`) | `ends::reset` |
| with one namespace, admins reset their own password like anyone — hole 5 closes by construction | — |
| "Forgot?" on `/login` points at the reset-invite flow (`InviteKind::Reset` exists; nothing links it) — the answer is "ask your admin for a reset link", said on the page | `web/apps/login` |
| invites drop their `site` field | `db/invite.rs` |
| the desk loses the Sites page; Users and Invites go top-level (`/sites/{id}/users` → `/users`); `docs/ui/auth.md`'s house line becomes "N people · N boxes · epoch E" | `web/apps/auth`, `ends`, docs |

## Migration

- **DB** (`db/data.rs`, versioned like the existing shape-change
  tests): fold `admins` + every site's `users` into the one map —
  admins become `Role::Admin`/`Role::Super` by their `_super`, site
  users become `Role::Member`; the (single, in practice) site's
  `max_age` and `claims` become the box settings. **A name collision
  refuses the boot loudly with the two records printed** — merging
  silently would guess at identity, and in practice deployments have
  one site and disjoint names.
- **Code deleted**: `Site`, `hosts`, `host_to_site_id`,
  `find_admin_site`, `assert_site_access`, `LoginQuery.admin`,
  `self_site`, `allow_admin`, the Sites UI. Net-negative LOC by a wide
  margin; `refresh.rs::mint` loses its site resolution and keeps its
  five refusals.
- **Tests**: the `household()` fixtures stop building sites; the
  serde-compat test gains the migration case; `tests/it` suites that
  register via the bootstrap arm keep working unchanged (fresh DBs).
- **Docs**: `ui/auth.md` (desk, access matrix rows stay — the four
  standings are unchanged), `docs/talebox_plan.md`'s doors wording.

## Sequencing — each step pays alone

1. **The live holes** — deletion revokes + tombstone, demotion
   revokes, last-super invariant, the `old_pass` field fix. No model
   change needed; these are correctness now.
2. **First-boot super** — the ceremony prompt + the fence on auth's
   mutating doors; `/register` narrows to the empty-map arm.
3. **The fold** — sites out, `role` in, endpoints flatten, UI follows.
4. **The login page** — Register tab out, "Forgot?" in, checkbox out
   (rides step 3).

## Decisions log

- **Sites deleted**, not deprecated: a concept no token ever carried
  can't be half-kept honestly. (Rejected: per-site audiences to make
  sites real — that's an IdP product, and nobody here is its
  customer.)
- **One record with a role field**, not admin-as-a-second-record: the
  two-record model is *why* promotion, self-reset, and identity
  collisions had no answers. (Rejected: keeping the split and adding
  cross-namespace uniqueness — closes the ambiguity, keeps the tax.)
- **Super minted at the terminal**, not by the first HTTP caller: the
  box's owner is the person at the TTY during the ceremony, not
  whoever races to a URL. The empty-map register arm survives only
  because the last-super invariant makes "empty" mean "unclaimed",
  and the dev lanes stand on it.
- **Departed names tombstone by default**: data is keyed by name
  everywhere, so name reuse is identity reuse; a super may reassign,
  but must own the sentence "the new bob inherits the old bob's
  tale". (Rejected: a reuse window — time doesn't make it safer.)
- **No forgot-password self-service** (email, questions): the
  household's recovery path is a person — the admin mints a reset
  link. The page says so instead of hiding it.
