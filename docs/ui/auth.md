# auth — the front desk

Auth's genre is the front desk and its arrival is *who's waiting on me?*;
the system's plan lives in `docs/ui/plan.md`. This doc owns the desk, the
access matrix the whole shell leans on, the ceremony grammar, and the
rooms behind the desk.

> **2026-08-28 — sites are gone.** `docs/auth_roles.md` supersedes this
> doc wherever the two disagree: there are no sites, no separate admin
> records, and no Admins room — one user map, a `role` field, Users and
> Invites top-level, the old site settings on `/settings`.
>
> **Status: built, steps 1–7** — the desk (`GET /auth/desk`, `Desk.svelte`),
> the gate's two sentences, the gated doors, pins' `dry_run`, the member's
> own sessions (`GET /auth/user/sessions`, `POST /auth/user/revoke`). Step
> 8 (the handshake atoms) is not. The four ceremony pages are **sections
> of `/app/auth/fed`** (`Federation.svelte` mounts `NodeInvites`, `Flip`,
> `Pins`, `RootKey`); `/fed/how` is the only other federation route. The
> fifth act — this box's own address — is the one card of Settings that is
> not a knob (`Address.svelte`, `POST /auth/fed/address`).
> `docs/ui/atlas.md` has the routes as built.
>
> **2026-09-07 — the hand-over is wired.** `POST /auth/users/{name}/reclaim`
> (docs/auth_roles.md, Decision 5) reaches People: it follows the New-user
> refusal for a departed name, super only — see "Users" below. And the
> profile photo already lives in Account (`Account.svelte`, the docs/ui/plan.md
> chore), not in chunk.
>
> **2026-09-07 — login's dead end is closed.** `/login` carries a quiet
> **Forgot?** beside the password field; it opens the forgot state on the
> same page (`/login/reset`, the old Reset tab's URL) with the one true
> sentence — ask an admin for a reset link, it opens here — and the change
> form for someone who still knows the old password, folded in beneath.
> The Reset tab is gone: the admin-minted link (People → *Reset link*,
> `InviteLink.svelte`) lands on `/login/invite?i=&s=`, which `Invite.svelte`
> renders as the new-password-only form. Login stays standalone and
> achromatic; the `login?path=` chore is done — `login_href()` / `login()`
> in `@utils/utils` back samn's door, auth's `Home.svelte` and the `Gate`
> every island stands behind.
>
> **2026-09-07 — the flip fences before it signs** (FED-4b). `POST
> /auth/fed/flip` mints epoch+1, carries it to the box losing the pen and
> waits for that box's own word that it read it (`Gossip::fence_owner`;
> in-process when the old owner is this box), and only then accepts and
> pushes — a silent owner refuses the flip and nothing is written; `dead`
> skips the wait. `FlipPlan.fenced` carries that word (empty on a dry run);
> `Flip.svelte` doesn't show it yet, and the aftermath should. Known gap: a
> box that booted *fenced* because its own doc won't read (`Fed::closed`,
> FED-2) answers `GET /auth/fed` as `federated: false` with the read error
> as `why`, so the screen says *Your box is on its own* over a box that is
> refusing every write — the line under the headline is true, the headline
> is not.

## The desk — the one screen

Nobody browses auth for fun. The landing owes the queue, not the
inventory; People is a room you walk into. Three bands, in the order of
who is owed an answer:

| band | shows | the act |
|---|---|---|
| **Waiting** | pending joins, oldest first, each with name, tier, household and age | a look into the ceremony |
| **Invites** (the *Expiring* band) | every live link, both kinds, soonest to lapse first | revoke inline |
| **The house** | `N people · N boxes · epoch E` and the named doors | walk in |

**Waiting** is the one thing that must not be missable: `get_joins` returns
them in the order a queue is worked. A row links into the family page,
where the approve ceremony lives — the desk does **not** approve inline,
because a signature comes with a map, an attestation and an aftermath.
Where the signature would happen is said once under the queue (`You can
sign these here.` / `Signing happens on <box>.`), never on every row.

**Invites** merges member and node links, soonest to lapse first. Revoke is
inline because revoking signs nothing; each row links to the page that
minted it. Only the keeper sees the Federation and Settings doors.

**The empty verdict.** With nothing to work on the desk says one sentence —
*"Nobody's waiting on you."* — and nothing else. The first two bands used to
be drawn empty under it, each keeping the mark it wears when it has rows and
the name those rows hang under and answering for itself in one quiet line
(`Waiting · nobody's knocking`, `Invites · no live links`); that was a lot of
talk to say nothing was happening. The question is still *who's waiting on
me?*, and with nobody at it the sentence is the whole answer.

**Freshness.** A join lands *while* the admin stares, so the desk polls its
one endpoint every ~20s while the tab is visible and stops on
`visibilitychange: hidden` — comfortably inside auth's 2/s-per-IP budget,
zero new machinery. No socket, on purpose: the island's destroy contract
stays "nothing to release".

**One truth, one place.** Home's family line and the chrome's badge link
to the desk; they never re-render the queue, which lives in one room.

## Who may stand where — the access matrix

This section is system-wide — it touches chunk, kurji and the shell — but
auth owns *people*, so auth's doc owns who may stand where; other islands'
docs reference it.

The matrix as built (2026-09-07):

| surface | guest | member | admin | super |
|---|---|---|---|---|
| `/` guest door | renders; one quiet `Sign in` | → | → | → |
| `/app` home | mounts; strips silently absent | strips per capability | + family line | → |
| `/app/chunk` | gate refusal | works | → | → |
| `/app/kurji` | gate refusal | works | → | → |
| `/app/vreji` | gate refusal | the caretaker's refusal | same refusal | works |
| `/app/auth/account` | gate refusal | works | → | → |
| `/app/auth/…` panel | gate refusal | refusal, signposted to Account | desk, People, Invites | + roles, the ceremonies, settings |
| `/app/auth/fed`, `/app/auth/settings` | gate refusal | refusal | refusal | works |
| `/login` | the threshold | → | → | → |

**Super has the box, admin runs the people** (`docs/auth_super.md`). Every
ceremony on `/app/auth/fed` enrols or places a *box*, and both halves of
`/settings` are household-wide defaults, so neither is a half-page an admin
reads. The desk follows the same rule server-side: an admin's
`GET /auth/desk` carries no joins, `waiting` is 0, and node invites are not
in their list, because **admins see nothing they cannot act on**. The house
line stays for everyone — a fact, not a door.

The principle every gate answers to: **every island declares its gate, and
every gate is a door, not a wall.** No island mounts ungated without a real
guest story, and today none has one.

### The gate learns two sentences

`Gate.svelte` holds two different facts, and each gets its own sentence:

- **Guest** → *"This is for members."* with **Sign in** as the primary act,
  through `login_href()` so they land back where they knocked.
- **Insufficient role** → the room's own sentence (`what`) plus a signpost
  to what *is* theirs: *Your account →*. The "sign in as someone else"
  escape stays, demoted to a quiet second line — it is real (the family
  shares devices) but it is nobody's main path.

No silent redirects either way: a member following a stray admin link
should understand where they arrived, not be teleported to their profile.

### The doors that were open by accident

- **chunk and kurji gain `Gate(logged_in)`.** A guest used to land in a dead
  room that 403s on the first write and read that as a broken app, not a
  locked one. Chunk's public-chunk story is named and deferred; the gate ships now.
- **`Account.svelte` gains `Gate(logged_in)`** — deliberately open to every
  member, accidentally open to ghosts.
- **The guest door** stays a website — byte-stable, no cookie, no JS gating
  — and gained one static, quiet `Sign in` link to `/login`, so a
  logged-out member at their own front door has a handle.

## The ceremonies — one grammar, five acts

Flip established the grammar, and this doc canonizes it. Every ceremony
page is the same sentence:

> **state** → **intent** (a form) → **plan** — computed by the server
> (`dry_run`), never guessed client-side → the **map morphs** into the
> after → the dangerous path waits behind a **typed attestation** → a
> **confirm** that restates the act → an **aftermath** that names what did
> *not* happen (the keys still owed, the file still to carry).

The plan-from-the-server rule is the load-bearing one: the sentence on the
button and the thing behind it cannot drift, because they are the same code
path.

### Move a pen — the reference

The pattern, end to end: dry-run preview, deliverability as the one
question that matters, death attestation typed out, the map focused on the
two boxes the pen crosses. Since 2026-09-07 the old owner's own word rides
the plan as `fenced`. The dataset is picked, not typed — a `<select>`
(`DatasetPick.svelte`), because Android Chrome renders a `<datalist>`'s
options in the keyboard strip. The options are the server's
(`DocView::known`: the pool's heads ∪ the spine datasets a slepau seals,
minus `knobs`), names bare — which box holds a pen is the record's `write`,
never a prefix.

### Hand over the root key

`RootKey.svelte` carries the same grammar — split-brain attestation, the
owed-key aftermath — and has its route now; the orphan is closed.

### Invite a node

Mint + approve. With the desk as the queue's headline, this page is the
*acts* — minting a link, signing a join into the document — not the queue's
home; the waiting list stays visible here, fed by the same data the desk
reads.

### Pins — the laggard

The laggard joined the grammar: one editable list, a real confirm
(`Save — signs epoch N+1`), and a plan — `put_pins`'s `dry_run` says which
datasets gain or lose a copy on which box, and the map highlights them,
before the signature. The dataset is picked (`DatasetPick.svelte`), offered
over what is not yet on that node's list, so the row lands valid; `closure`
— a checkbox wearing a jargon word — reads **and what it reaches**.

### The address — the box's own line

The one act that is *not* on the family page: it lives as its own card on
**Settings** (`Address.svelte`), next to the knobs and deliberately not one
of them — the address is a line in the record, not a local preference. It is
the same grammar with the plan's two halves said as `before` → `after`, and
its aftermath is only *who knows*: peers take the new epoch off the wire, so
there is no key to carry and no file to move. `docs/auth_super.md` §10 has
the card's own paragraph.

## Account — the member's room

Behind `Gate(logged_in)`. Who you are to the *system* — photo, birthdate —
not to any island. And what you are allowed, read-only: *You have 5 GB of
media (1.2 used) · your assistant has no web search* — an allowance is a
fact about you, and this is your page. Your own sessions live here too,
with one **Sign out everywhere**, self-scoped so the request can only ever
be about you (`GET /auth/user/sessions`, `POST /auth/user/revoke`) — the
non-admin's front desk for "my phone is gone".

The families this install holds live here too — the list, the running one
tagged `here`, a tap on another to move the whole app there (a real page
load, never a route), and **Add a family** (the shell's `/#change-node`) —
and with them the one line saying which road reaches this box, read off
`/auth/fed`'s own node row (`@utils/reach`). Both rode elsewhere until now:
the list in the identity card, the road a strip on home. Neither is about
arriving — the card is identity, the road is a fact about the box, and the
page behind the gear is where the rest of what is yours lives
(docs/ui/chrome.md, "Relocations"; docs/family_client.md, "Multi-family").

The page is also where the *device's* switches stand — facts about this
browser or phone, not about the account: **Chat alerts** (`@stores/alerts`,
tavla's tab voice, a browser only) and **Background sound**
(`@stores/background`, on by default — whether the family's one media element
keeps playing while the page is hidden; `docs/ui/chrome.md`, "The sound,
once").

## Users

The deep screen — sessions, revoke-with-watermark, claims — with the claims
editor grown up. Every claim has a real control (`Claims.svelte`, rendered
from `config/claims.toml`): one editor on all four surfaces — a person's
record, the household's defaults, an invite, and Account read-only. A
person's page shows every claim in its resting state (`no limit`, every
tool on, every grant off), the record's map gaining a key only where a
control was turned; a claim the table has never heard of is shown as it is,
removable and never addable. The summary is a sentence — `5 GB of media ·
no web search` — never `Claims: 3`.

- `tools` is a claim, not a `tavla:tool:<name>` cap: a grant defaults to
  *no*, a tool to *yes* and is taken away. The person's list is a second
  filter under the box's own (`assistant.tools`), so a tool the household
  turned off shows disabled here.
- `user`, `role`, `iat` and `exp` are refused by name, not described as
  "ours and get overwritten" — that sentence is read *after* a claim
  quietly does nothing.
- The active dot is a word: one tone-colored `active` / `disabled` badge,
  the deepest satisfied rung said once.
- The role is a field on the record (docs/auth_roles.md, Decision 2): a
  badge on the row, a select in the detail, saved on the same endpoint,
  super-only — and no change may leave the box without an active super.
- **A departed name has one door** (docs/auth_roles.md, Decision 5, built
  2026-09-07). The box keeps no list of the departed, so reclaim follows
  the New-user refusal: a super who trips on it gets *Hand "bob" over?*
  with the consequence said (the new holder inherits the tale, the old
  sign-ins stay refused) and the password the new holder starts with; yes
  is `POST /auth/users/{name}/reclaim`. Invites refuse the same name with
  the same sentence and get no button — the super reclaims, then mints a
  Reset link.

## Invites

The shape is right: mint form → minted link (shown once, secret and all) →
outstanding list → service account, each in its own slice; top-level in the
panel, with the desk holding the aggregate. An invite carries the claims
control too: a kid is invited *with* a 2 GB limit and no `web_search`,
rather than invited and then edited. The service account's capabilities are
the same `caps` toggles — the two editors that had drifted apart are one
component now.
