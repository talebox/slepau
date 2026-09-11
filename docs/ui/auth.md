# auth — the front desk

`docs/ui/interiors.md` named auth's genre (the front desk) and its
arrival (*who's waiting on me?*), and left it one paragraph and "its
own session later". This is that session's doc — a sibling of
`docs/ui/vreji.md`, one level below `interiors.md`. It covers the
island's full plan: the desk, the access matrix the whole shell
leans on, a page-by-page pass over every room, the ceremony grammar,
and the backend the desk needs. It exists because the panel opens on
an inventory dump today, because one of the four ceremonies is
currently a blank page, and because "who may stand where" turned out
to be decided nowhere and enforced inconsistently.

> **2026-08-28 — sites are gone.** `docs/auth_roles.md` supersedes this
> doc wherever the two disagree: there are no sites, no separate admin
> records, and no Admins room — one user map, a `role` field, Users and
> Invites top-level, the old site settings on `/settings`. The sections
> below are updated where the change lands and left as written where
> they still hold.
>
> **Status: built, steps 1–7** — the desk (`GET /auth/desk`, `Desk.svelte`),
> the gate's two sentences, the gated doors, pins' `dry_run`, the member's
> own sessions (`GET /auth/user/sessions`, `POST /auth/user/revoke`). Step
> 8 (the handshake atoms) is not. One thing moved since the map below was
> drawn: the four ceremony pages are **sections of `/app/auth/fed`** now
> (`Federation.svelte` mounts `NodeInvites`, `Flip`, `Pins`, `RootKey`);
> `/fed/how` is the only other federation route. `docs/ui/atlas.md` has
> the routes as built.
>
> **2026-09-07 — the hand-over is wired.** `POST /auth/users/{name}/reclaim`
> (docs/auth_roles.md, Decision 5) reaches People: it follows the New-user
> refusal for a departed name, super only — see "Users" below. And the
> profile photo already lives in Account (`Account.svelte`, the plan.md
> chore), not in chunk.
>
> **2026-09-07 — login's dead end is closed.** `/login` has a quiet
> **Forgot?** beside the password field; it opens the forgot state on the
> same page (`/login/reset`, the old Reset tab's URL) with the one true
> sentence — ask an admin for a reset link, it opens here — and, folded
> in beneath it, the change form for someone who still knows the old
> password. The Reset tab is gone: the admin-minted link (People → *Reset
> link*, `InviteLink.svelte`) lands on `/login/invite?i=&s=`, which
> `Invite.svelte` already renders as the new-password-only form, so two
> tabs would have been two roads to one room. The URL→form map is
> `web/apps/login/view.js`, tested. The `login?path=` chore is done:
> `login_href()` / `login()` in `@utils/utils` (samn's door, auth's
> `Home.svelte`, and the `Gate` every island stands behind — kurji's
> store bounces nowhere anymore). Login stays standalone and achromatic.
>
> **2026-09-07 — the flip fences before it signs** (FED-4b). `POST
> /auth/fed/flip` mints epoch+1, carries it to the box losing the pen and
> waits for that box's own word that it read it (`Gossip::fence_owner`;
> in-process when the old owner is this box), and only then accepts and
> pushes — a silent owner refuses the flip and nothing is written; `dead`
> skips the wait. `FlipPlan` grew `fenced`, that word (empty on a dry
> run); `Flip.svelte` doesn't show it yet, and the aftermath should. Known
> gap: a box that booted *fenced* because its own doc won't read
> (`Fed::closed`, FED-2) answers `GET /auth/fed` as `federated: false`
> with the read error as `why`, so this screen says *Your box is on its
> own* over a box that is refusing every write — the line under the
> headline is true, the headline is not.

## The meaning

Nobody browses auth for fun. It is the ceremony app: everything an
admin does here is *for* somebody — a box staring at "Waiting for
approval…", a cousin holding an invite link that is quietly burning
down, a member locked out of their own account. The front desk's
question is not "what does the database contain?" — it is **"who's
waiting on me?"**, and the home screen sorts by exactly that:

1. **Waiting** — pending node joins. The plan already calls this the
   one thing that must not be missable.
2. **Expiring** — outstanding invites, member and node alike. A minted
   invite is a promise with a fuse on it.
3. **The house** — the passive roster: people, boxes. The archive,
   beneath the work.

vreji.md drew the boundary this doc inherits: *evidence → vreji,
work → auth*. The observatory watches and never acts; the desk is
where the buttons live. A watchman line in vreji may link here; the
approve button never lives there.

## Three kinds of room

The island's pages fall into three shapes, and the shape dictates
what each page owes its visitor:

| kind | pages | owes you |
|---|---|---|
| **the desk** | the landing | the queue, freshest first |
| **state pages** | People, Invites, Settings, Federation | inventory with scent, edits that save |
| **ceremony pages** | node invites, flip, root hand-over, pins | a plan before a signature |

A ceremony signs the placement doc at epoch+1; a state page never
does. Pins currently violates this line from the other side — see
its section.

## The map

```
/app/auth/                    THE DESK         admin   (the landing)
/app/auth/account             your account     member
/app/auth/users               people           admin   (roles edited here, super-only)
/app/auth/invites             invites          admin
/app/auth/settings            box settings     admin   (the old site's max_age/claims)
/app/auth/fed                 the map & state  admin
/app/auth/fed/invites         invite a node    admin   (mint + approve)
/app/auth/fed/flip            move a pen       admin
/app/auth/fed/root            hand over root   admin   (route the orphan)
/app/auth/fed/pins            pins             admin
/app/auth/fed/how             how it works     admin
```

Navigation stops being icon-archaeology: the desk owns real named
links. There is no Sites page and no Admins page — the box is one
household with one list of people, and a person's role is a field on
their record (docs/auth_roles.md, Decisions 1–2).

## The desk — the one screen

```
  Front desk
┌─ WAITING ──────────────────────────────────────────────────────────┐
│ ⏳ lusab wants to join — member, household south, 2h ago  │
│    signing happens on this box ✓          [Have a look →]│
├─ EXPIRING ─────────────────────────────────────────────────────┐
│ 🔗 invite for babab — 3h left                     [Revoke]│
│ 🔗 node invite hodih (blind, south) — 2d left    [Revoke]│
├─ THE HOUSE ──────────────────────────────────────────────────┐
│ 4 people · 3 boxes · epoch 7                             │
│ People →   Invites →   Federation →   Settings →         │
└──────────────────────────────────────────────────────────┘
```

**Waiting.** Pending joins, oldest first — `get_joins` already
returns them that way ("the order a queue is worked"; the backend
has been waiting for this UI). Each row carries full scent: name,
tier, household, age. The row links into `/fed/invites`, where the
approve ceremony already lives — the desk does **not** approve
inline. Approval is a signature with a map and an aftermath, and
that furniture stays on its own page; the desk's job is that you
cannot miss the knock. One nuance rides the row: when the root key
is not on this box, the row says so right there ("signing happens
on `lusab`") instead of letting the admin walk into a ceremony
that refuses.

**Expiring.** Both invite kinds merged, sorted by time left. Revoke
is inline — revoking signs nothing, so it is desk work, not a
ceremony. Each row links to the page that minted it.

**The house.** One line of counts — `N people · N boxes · epoch E` —
and the named doors. Roles are edited on the People page (the select
is super-only); there is no separate Admins door.

**The empty verdict.** When nothing needs a human the desk still
answers the question: *"Nobody's waiting on you."* plus the house
line. The empty state is auth's atoms threshold — see the motion
section.

**Freshness.** A join lands *while* the admin stares at the desk,
and a front desk that doesn't notice the doorbell is a bad desk.
Auth deliberately holds no socket (the island's destroy contract:
nothing to release), and that stays true. The desk polls its one
endpoint every ~20s while the tab is visible and stops on
`visibilitychange: hidden` — comfortably inside auth's 2/s-per-IP
budget, and zero new machinery.

**One truth, one place.** The home island's family line — faces and
names on the left, the boxes as the map's own marks on the right,
with `4 people · 3 boxes · 1 waiting` kept as the row's label for
anyone reading by ear — and the chrome's future approval badge are
*links to* the desk, never re-renderings of it. They read the same
answer (`waiting`, `people` and the named `members` all ride
`GET /fed` for exactly this reason: a face per request is a budget
home doesn't have); the queue itself renders in one room.

## Who may stand where — the access matrix

This section is system-wide — it touches chunk, kurji and the shell
— but auth owns *people*, so auth's doc owns "who may stand where".
Other islands' docs reference it.

The matrix as audited (2026-08):

| surface | guest | member | admin | super |
|---|---|---|---|---|
| `/` guest door | renders, **no sign-in affordance** | bounce to `/app` | → | → |
| `/app` home | mounts; strips silently absent | strips per capability | + family line | → |
| `/app/chunk` | **no gate** — empty well, 403 on write | works | → | → |
| `/app/kurji` | **no gate** — same failure | works | → | → |
| `/app/vreji` | shrug + "Sign in as someone else" | same shrug | same shrug | works |
| `/app/auth/account` | **no gate** — phantom settings page | works | → | → |
| `/app/auth/…` panel | gate refusal | refusal, no signpost | desk, People, Invites | + role edits |
| `/app/auth/fed`, `/app/auth/settings` | gate refusal | gate refusal | gate refusal | works |
| `/login` | the threshold | → | → | → |

**Super has the box, admin runs the people** (`docs/auth_super.md`).
The family page and the box settings are whole rooms of the keeper's,
never half-pages an admin reads: every ceremony on `/app/auth/fed`
enrols or places a *box*, and both halves of `/settings` — how long a
sign-in lasts, what every member's token carries — are household-wide
defaults. The desk follows the same rule from the server side: an
admin's `GET /auth/desk` carries no joins, `waiting` is 0, and node
invites are not in their list, because **admins see nothing they
cannot act on**. The house line (`N boxes · epoch E`) stays for
everyone — a fact, not a door.

Four holes, one principle. The principle first: **every island
declares its gate, and every gate is a door, not a wall.** No island
may mount ungated unless it has a real guest story — and today none
does.

### The gate learns two sentences

`Gate.svelte` currently conflates two different refusals into one
ASCII shrug plus an oddly-worded "Sign in as someone else". They are
different facts and get different sentences:

- **Guest** → *"This is for members."* with **Sign in** as the
  primary action, through `login_href()` so they land back where
  they knocked. For a guest, signing in is the fix, not an
  afterthought link.
- **Insufficient role** → *"This is the admins' desk."* plus a
  signpost to what *is* theirs: *Your account →*. No silent
  redirects: a member following a stray admin link should
  understand where they arrived, not be teleported to their
  profile and left to wonder. The "sign in as someone else" escape
  stays, demoted to a quiet second line — it is real (the family
  shares devices) but it is nobody's main path.

Fixing Gate fixes vreji's shrug for free. Changing *who* may read
vreji is out of scope here (vreji.md: super-only stands).

### The doors that were open by accident

- **chunk and kurji gain `Gate(logged_in)`.** A guest walking
  through a gear currently lands in a dead room — an empty well
  that 403s on the first write — and diagnoses a broken app, not a
  locked one. Chunk *has* a future guest story (public chunks exist
  in the data model; the Preview route is a comment today); it is
  named and deferred, and the gate ships now.
- **`Account.svelte` gains `Gate(logged_in)`.** Deliberately open
  to every member, accidentally open to ghosts.

### The guest door

`/` stays a website — byte-stable, no cookie, no JS gating, exactly
as plan.md decreed — and gains **one static, quiet `Sign in` link**
to `/login`. A logged-out member standing at their own front door
currently has no handle at all; the gears route them into gated
rooms, which now works (every room gates), but the direct handle
costs one `<a>` and no bytes of principle.

Gears filtering by access — members see only the islands they can
enter, guests see all gears as the pitch — is vreji.md's decision,
referenced here, not re-made.

## The state pages

### Settings (was: Sites)

Sites are deleted (docs/auth_roles.md, Decision 1). The two things a
site genuinely provided — how long a sign-in lasts, and the
household's default claims — are box settings now, on `/settings`,
edited as one record. Hosts are gone with the sites: which door you
walked through is nginx's business, never identity's.

### Users

The deep screen stays — sessions, revoke-with-watermark, claims are
genuinely good detail work. Two upgrades pay their way:

- **Every claim gets a real control** (2026-09-08, `docs/auth_super.md`
  §11). `home` got one first — the page spent a paragraph explaining it
  was "the one claim with a shape" and then handed you freetext JSON —
  and the rest have followed: `Claims.svelte`, rendered from
  `config/claims.toml`, is now the one editor on all four screens
  (a person's record, the household's defaults, an invite, and an
  Account read-only). **There is no key box, no value box and no
  "Add."** A person's page shows every claim in its resting state —
  `stays local`, `no limit`, every tool on, every grant off — and the
  record's map gains a key only where a control was turned. The map
  stays open for *services*, not for keyboards: a claim the table has
  never heard of is shown as it is with a `×`, removable and never
  addable. The summary is a sentence — `5 GB of media · home lusab ·
  no web search` — never `Claims: 3`.
- **`tools` is new, and is a claim rather than a `tavla:tool:<name>`
  cap.** A grant defaults to *no*; a tool defaults to *yes* and is
  taken away. The person's list is a second filter under the box's
  own (`assistant.tools`): box ∩ person, so a tool the household has
  off shows disabled here, `off for the whole box`.
- **`user`, `role`, `iat` and `exp` are refused by name**, not
  described as "ours and get overwritten" — a sentence somebody reads
  *after* saving a claim that quietly does nothing.
- **The active dot becomes a word.** A bare green/red circle beside
  a claims count is a mystery glyph. One tone-colored badge —
  `active` / `disabled` — same rule as the sync ladder: the
  deepest satisfied rung, said once, in words.
- **The role is a field on the record** (docs/auth_roles.md,
  Decision 2): a badge on the row, a select in the detail, saved on
  the same endpoint as everything else. Only a super may change it,
  and no change may leave the box without an active super.
- **A departed name has one door** (docs/auth_roles.md, Decision 5,
  built 2026-09-07). The box keeps no list of the departed for the
  page to read — data is keyed by name, so a deleted `bob` is a
  tombstone, not a row — and the New-user refusal is how an admin
  learns a name is one. So the hand-over follows that refusal: a
  super who trips on it gets one more question, *Hand "bob" over?*,
  with the consequence said (the new bob inherits the old one's
  tale, the old one's sign-ins stay refused) and the password the
  new holder starts with; Yes is `POST /auth/users/bob/reclaim`.
  Everyone else keeps the sentence, which already names who to ask.
  `reclaim.js` holds the who-sees-it decision, with its test. The
  Delete confirm says the tombstone up front. Invites refuse the
  same name with the same sentence and get no button — a reclaim
  needs a password an invite never has; the super reclaims, then
  mints a Reset link.

### Invites

The shape is right: mint form → minted link (shown once, secret and
all) → outstanding list → service account, each in its own slice.
Top-level now (`/invites`); the desk holds the aggregate.

**An invite carries the claims control too** (`docs/auth_super.md`
§11): `new_invite` already took `claims`, so a kid is invited *with*
a 2 GB limit and no `web_search` rather than being invited and then
edited. The service account's "Capabilities" box is the same `caps`
toggles, each grant with its sentence — the two editors that had
drifted apart are one component now.

### Admins — gone

Superseded by `docs/auth_roles.md` (Decision 2): an admin is not a
second record, so there is no second roster. The paragraph this
section used to hold — "a UI that pretended otherwise would be lying
about the data model" — was true, and the data model is what changed:
one map, one page, a `role` field.

## The ceremonies — one grammar, four acts

Flip established the grammar, and this doc canonizes it. Every
ceremony page is the same sentence:

> **state** → **intent** (a form) → **plan** — computed by the
> server (`dry_run`), never guessed client-side → the **map morphs**
> into the after → the dangerous path waits behind a **typed
> attestation** → a **confirm** that restates the act → an
> **aftermath** that names what did *not* happen (the keys still
> owed, the file still to carry).

The plan-from-the-server rule is the load-bearing one: the sentence
on the button and the thing behind it cannot drift, because they
are the same code path.

### Move a pen — the reference

Already the pattern, end to end: dry-run preview, deliverability as
the one question that matters, death attestation typed out, map
morph focused on the two boxes the pen crosses. Voice nits only —
and, since 2026-09-07, the old owner's own word rides the plan as
`fenced` (the header note); the aftermath is where it belongs.

**Pick, don't type** (2026-09-08, `docs/auth_super.md` §12). The
dataset was an `<input list="datasets">`, and the diagnosis was not
CSS: **Android Chrome renders a `<datalist>`'s options in the
keyboard's suggestion strip**, not as a dropdown — which is where
the suggestions went. It is a `<select>` now (`DatasetPick.svelte`,
shared with Pins), and Android draws a native select as a bottom-sheet
picker. The options are the server's:
`DocView.known` is the pool's heads ∪ the spine datasets a slepau seals
(`auth`, `chunk`, `media`, `zarci`), minus `knobs`
— a pen on another box's own settings means nothing. Names are bare:
which box holds a pen is the record's `write`, never a prefix. The web
computes nothing, and a name the doc doesn't know is not offered,
because `PinView::of` would call that pin incomplete and offering it
is offering a mistake.

### Hand over the root key — the orphan

`RootKey.svelte` is a complete, correct ceremony page — same grammar
as Flip, split-brain attestation, the owed-key aftermath — **and it
is not routed**. `Federation.svelte` and `NodeInvites.svelte` both
link to `/fed/root`; `AdminPanel.svelte` never registers the route
or imports the component, so the fourth ceremony renders a blank
page. The fix is one route and one import. Ship it first; it is the
cheapest whole-ceremony restoration this plan contains.

### Invite a node

Keeps mint + approve. With the desk as the queue's headline, this
page's identity sharpens: it is the *acts* — minting a link,
signing a join into the document — not the queue's home. The
waiting list stays visible here (the approve buttons are here), fed
by the same data the desk reads.

### Pins — the laggard

The gap is principled, not cosmetic: **Pins signs epoch+1 on a bare
Save with no plan, no confirm and no map** — the only ceremony
whose click is never shown its consequences. Three steps, in order
of obligation:

1. **One list, not two.** The current pins and the edit list sit on
   one screen separated by an `<hr>` — two truths a reader must
   diff. Merge into one editable list.
2. **A confirm that restates**: "Save — signs epoch N+1" moves from
   button caption to an actual Confirm, like its siblings.
3. **A plan.** `put_pins` grows `dry_run` (small backend change) so
   the page can say what changes — which datasets gain or lose a
   copy on which box — and the map can highlight them, before the
   signature.

Since 2026-09-08 the dataset is picked, not typed: the same
`DatasetPick.svelte` Flip uses, offered over what is *not* yet on
that node's list, so the row lands valid. And `closure` — a
checkbox wearing a jargon word — reads **and what it reaches**; the
hint paragraph above the list still explains what that means.

### How this family works

The theory page is doing its job — it pays for itself by shortening
the ceremonies, and every picture on it is the real renderer with a
fictional doc, so teaching cannot drift from truth. No changes.

## Account — the member's room

Gains `Gate(logged_in)` (above). Stays what it is: who you are to
the *system* — photo, birthdate — not to any island.

**And what you are allowed**, read-only (`docs/auth_super.md` §11):
*You have 5 GB of media (1.2 used) · your home box is lusab · your
assistant has no web search.* Today the limit is visible only as an
`∞` or a number in media's header, which is the wrong room for it —
an allowance is a fact about you, and this is your page.

**Step two, named now, shipped later: your sessions.** Today only
an admin can see or revoke a member's outstanding tokens. The
member-facing counterpart — a list of your own sessions and one
**Sign out everywhere** button (self-revoke) — is the honest front
desk for the non-admin, and the backend is small: a self-scoped
sessions view and a self-revoke on `/auth/user`. It ships after the
desk, as its own step.

## The motion layer — the handshake

interiors.md gave auth its dialect: *the atoms pair — two arcs
meet, a link closes into a ring — the handshake.* Thresholds only:

- the **standalone guest door's hero** — the lock-and-key SVG in
  auth's `Home.svelte` is the handshake's eventual seat;
- the **desk's empty state** — "Nobody's waiting on you." *is* the
  identity animation's moment: nothing to work on, the room shows
  what it is for;
- a loading moment, if one exists long enough to matter.

All gated on the atoms playground (interiors.md, sequencing step 1
— *play before you tokenize*). Nothing in this doc blocks on it,
and no atoms appear on the desk while it has work to show.

One chore folds in as the file is touched (plan.md already lists
it): the ad-hoc role colors in auth's `Home.svelte`
(`super`/`admin`/`user`) fold into the hue vocabulary. The other —
its hand-built `login?path=` — is done: `Home.svelte` calls `login()`
from `@utils/utils`, which builds the URL through `login_href()`.

## The endpoints

One new door, one grown one, one bug fix:

```
GET  /auth/desk          NEW   the whole desk, one request  (admin)
POST /auth/fed/flip            unchanged — dry_run exists
POST /auth/fed/root/handover   unchanged — dry_run exists
PUT  /auth/fed/nodes/{n}/pins  grows dry_run                (admin)
     /app/auth/fed/root        routed (frontend one-liner)
```

**`GET /auth/desk`** answers in one response:

- `joins` — the full records, oldest first (`db.get_joins`);
- `invites` — every live invite the admin may see: site invites
  across their sites (needs one new db method,
  `get_all_invites(admin)` — today invites are only reachable
  per-site) merged with node invites, each row carrying kind,
  target, issuer, expiry;
- `counts` — people, sites, boxes, epoch, `holds_root` — the house
  line and the "signing happens elsewhere" nuance.

Why a new endpoint instead of fattening `GET /fed` further: `/fed`
is the ceremony doc — the placement view — and the desk is a
different question asked at a different rhythm (polled). The rate
limit is also the design constraint that makes aggregation
server-side: 2/s per IP, and `Federation.svelte` already wrote the
rule down — a page that asks twice for one header is a page that
429s on a slow phone. The desk asks once.

**Step two** (with Account's sessions): a self-scoped sessions view
and self-revoke on `/auth/user`.

## What this refuses

- **An inventory landing.** The queue is the headline; Sites is a
  room, not the door.
- **Inline approve on the desk.** The signature keeps its map, its
  attestation and its aftermath; the desk keeps the knock audible.
  (Revoking an invite stays inline — it signs nothing.)
- **A second rendering of the queue.** Home's family line and the
  chrome's badge link to the desk; they never re-render it.
- **A socket in auth.** The destroy contract stays "nothing to
  release"; the desk polls, visibly-tabbed, inside the budget.
- **Silent redirects at gates.** A refusal names the room and
  signposts yours; it never teleports.
- **Ungated islands without a guest story.** chunk's public-notes
  story is deferred, not denied — the gate ships first.
- **An epoch signed without a plan.** Pins joins the grammar; no
  ceremony's click outruns its consequences.
- **Atoms on the working desk.** The handshake plays at thresholds:
  the guest hero, the empty verdict. A busy queue is a working
  screen.

## Sequencing — each step pays alone

1. **Route `fed/root`.** One import, one route; a whole ceremony
   returns. No reason it waits for anything.
2. **Gate the open doors** — chunk, kurji, Account get
   `Gate(logged_in)`; Gate learns its two sentences; the guest door
   gains its static Sign in link. System-wide honesty, no backend.
3. **`GET /auth/desk`** — the db method, the endpoint, tests. The
   frontend can build against it the same day.
4. **The desk page** — three bands, empty verdict, polling; Sites
   moves to `/sites`; the `h1` icons retire; `AdminPanel` reroutes.
5. **Pins joins the grammar** — merged list, confirm, then
   `dry_run` + map.
6. **State-page upgrades** — the `home` claim picker, the active
   badge, the counter nit. Fold-ins as files are touched: role
   colors, `login?path=`.
7. **Step two** — Account's own sessions + sign-out-everywhere.
8. **The handshake** — after the atoms playground lands
   (interiors.md step 1), the guest hero and the desk's empty
   verdict get their moment.

Steps 1–2 are shippable this week and pay alone; 3–4 are the doc's
core; 5–7 ride behind; 8 waits on a playground that three other
islands also want.

## Decisions log

- **Queue contents: joins + invites.** Warnings (root not here,
  wire down) stay on Federation; disabled users and revocations are
  state, not queue.
- **Freshness: gentle polling** (~20s, visible tab only). No socket.
- **New endpoint** (`/auth/desk`), not a fatter `/fed`.
- **Desk links to the ceremony; no inline approve** — revisit only
  if the two-hop pattern measurably annoys.
- **No silent redirect for non-admins** on the panel: honest
  refusal + signpost to Account. (Rejected: auto-routing members to
  their profile — confusing when the link was a mistake.)
- **"Expiring"**, not "Burning", for the second band.
- ~~**Admins stays its own page** — different record, different room.~~
  Superseded by `docs/auth_roles.md`: one record, a `role` field, one
  People page.
- **vreji's gate policy out of scope** — vreji.md owns it.
- **Account sessions = step two**, named in this doc so the desk
  doesn't grow it by accident.
- **Chunk's guest story deferred, named** — public chunks exist in
  the model; the island gates on logged-in until that story is
  designed.
