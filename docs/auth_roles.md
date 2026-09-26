# Auth — people, roles, and the one door (decisions)

> **Status: executed, 2026-08-28.** The fold, the role field, the
> first-boot super, the login page and the desk all landed; the DB
> migration is `slepau/auth/src/db/data.rs` (version 1, collisions refuse the
> boot). The "Ground truth" section below describes the code as it *was*
> — kept as the record of why.

The one-line version: **a box is a household, a household has one list of
people, and a person's role is a field, not a second record.** The first
super is made at the terminal, at first boot.

## Decision 1 — sites are gone

One user map per box; multi-tenancy here is the household, on the
placement doc.

| the site had | it becomes |
|---|---|
| `users` | `DBAuth.users` — the one map |
| `max_age` | one box setting |
| `claims` (`home`, default `media_limit`) | box default claims, layered under the user's as site claims were |
| `hosts`, `host_to_site_id`, `"any"`, `admin.sites` | deleted — which door you walked through is nginx's business (`config/routes.toml`), never identity's |
| `allow_admin` | deleted (it was already dead) |

**Version 1 is the one-map household** (`slepau/auth/src/db/data.rs`):
`users` with a `role` field — admins become `Role::Admin`/`Role::Super`,
site users `Role::Member`, and the site's `max_age` and `claims` become
the box settings; two old records holding one name **refuse the boot**.

## Decision 2 — one record, four standings

The record (`User`): `user`, `pass`, `role: Role`, `active`, `claims`
(`caps`, `home`, `photo`, `media_limit`), `revoked_at`, `sessions`, `devices`.

| standing | is | may |
|---|---|---|
| guest | no record | read public chunks/media; redeem an invite |
| member | `Role::Member` | their own account, sessions, devices; the apps |
| admin | `Role::Admin` | the desk: users, invites, reset links |
| super | `Role::Super` | + the box: roles, ceremonies, settings, vreji |
| service | a member whose claims carry `caps` | exactly its grants — unchanged, no second user type |

- `caps` stay orthogonal to role — a grant, not a standing — but
  `docs/auth_super.md` Decision 2 supersedes the rest: `can`
  short-circuits for a super only, and ceremonies moved because they enrol
  *boxes*. Tokens carry the login's standing — that doc's Decision 1, one
  `role` word — and the username is the person, across every slepau.

## Decision 3 — registration: the terminal mints the first super

**The first super is created during `talebox` first boot**
(`slepau/talebox/src/first_boot.rs`), in the same TTY ceremony that prints
the recovery passphrase.

- **New household**: prompt a username and password (`REGEX_*` rules) and
  write the super into auth's DB; non-interactive refuses rather than mint
  an account nobody named.
- **Already set up**: a box with no super gets the same prompt on its next
  interactive boot — a box that serves has a super.
- **Join** mints no super: the household's people live where auth's pen
  is, and auth's mutating doors refuse on a penless box.

`/auth/register` keeps one arm — **while the user map is empty** — for the
dev/e2e lanes; every call after the first refuses: *"Ask for an invite
link."*

## Decision 4 — promotion is a field flip, demotion is a revocation

- `role` changes by a super, on the one endpoint that edits a user:
  Member ↔ Admin ↔ Super — no record moves, the person keeps everything.
- **Every demotion revokes** (role down, `active: false`, caps shrinking
  on a service): the role rides the token, so **the token must die with
  the standing**. Promotion may wait for the next login.
- **The last-super invariant**: no operation — delete, demote, deactivate,
  by anyone — may leave the box without an active super. It is also what
  disarms the `/register` bootstrap re-arm.

## Decision 5 — deletion is a revocation plus a tombstone

- Delete revokes first (**watermark published, sockets closed**, devices
  cleared), then removes.
- A `departed: BTreeMap<String, u64>` (name → deleted-at second) merges
  into `revocations()`, prunable after `TOKEN_MAX_AGE_CAP` — closing the
  reactivation hole where deletion *removed* a watermark.
- **A departed name is not reusable** unless a super explicitly reassigns
  it: data is keyed by name, so name reuse is identity reuse — the new
  holder inherits the old one's tale.
- Deletion writes `auth_user_del` to vreji (actor = the admin,
  subject = the departed).
