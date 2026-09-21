# Federation, made visible — one map, one morph

> **Status: built** (swept 2026-09-21) — the ceremonies are sections of
> `/app/auth/fed`, and the map, the morph and the teaching loop are in
> ("Sequencing"). The tree adds two corrections to that section: the map
> rides the tour, not the solo state, and the guest-door still
> (`web/apps/talebox/GuestFed.svelte`) has no page mounting it — "Where it
> appears" D already calls the guest door *later*. One validation is still
> owed: the `app stack --bundled` webview pass for steps 4–5 ("Validation")
> — it needs a webview and a human.

> the panel is the people/nodes island; the chrome badges its approvals
> — `docs/ui/plan.md`, "The revamp, per app"

This is the chapter `docs/ui/plan.md` leaves open for auth: how the
family — boxes, households, pens, copies — becomes something a person
can *see*, and where that lives. It also settles what a tier is, which
is the concept the current screens explain last and need first.

## The gap

Every concept in the ceremonies is explained at the moment you are
about to change it. That is the right instinct and it is why those
pages read well. But it leaves three holes:

1. **Household, copies and spread only mean anything together.** Each
   is defined where it is edited; the system they form is defined
   nowhere.
2. **It is all invisible until you are already federated.** The person
   deciding whether to federate at all sees "Your box is on its own"
   and a button. That is the moment the question is live, and we
   answer it with nothing.
3. **The safety line quotes numbers whose meaning is unreachable.**
   `Copies: 3 across 2` on the front door is a fact the reader has no
   way to interpret.

And the ceremonies themselves have gone long: `NodeInvites` opens with
two paragraphs of custody theory before the form, `Flip` with four
before you can type. Good prose, wrong place — it stands between a
person and a task they have already decided to do.

## What a tier is (and what root is)

A tier is **not** a permission level. `NodeEntry::tier()` derives it
from the caps the doc lists, and the caps map one-to-one onto **which
keys that box ends up holding**. There is no permission table anywhere
in the tree, and the UI must never imply one.

| Tier | Holds | Therefore can | By link? |
|---|---|---|---|
| Blind | the doc + the root public key | hold and verify ciphertext; read none of it | yes |
| Member | + the family key | open what it holds, serve reads, stand by | yes |
| Root | + `K_ROOT` | mint ids and sign the doc | **no** — see below |

**Root** is the box holding the pen for the family's constitution:

- Every ceremony rewrites the doc and signs epoch+1 with that key. The
  click *is* the signature — which is why `Ceremony::holds_root()` is
  "the one thing that decides whether a ceremony button does anything
  at all."
- Its **public** half is the family's trust anchor. Every joining box
  pins the root fingerprint from its invite and refuses any document
  not signed by it. That string is the entire root of trust, which is
  why `NodeInviteLink` says to read it out loud if you read the invite
  over the phone.
- **The epoch fence is its teeth.** Signing epoch+1 fences every box
  still on the old one, so this key is also how anything is revoked.
- **Root implies member.** `Doc::bootstrap` gives the first box
  `["member", "root"]`.
- **The secret never travels.** `keys_for(Tier::Root)`: *"never
  travels. A second root-tier box gets it from the recovery kit, in
  person, or it does not get it."*

There is normally exactly one, and it is this box.

## The one visualization

The architecture hands us the answer, so we take it rather than
invent one:

> **The placement doc is the state. An epoch is a transition. So
> there is exactly one visualization — a map of the doc — and every
> ceremony is that same map morphing from epoch N to epoch N+1.**

Not a family of diagrams. One renderer plus a diff mode.

### The doc is the diagram

Same rule the plan set for the gears: *live, from truth; if it can't
be labeled and state-truthful it doesn't ship.* A hand-drawn
federation picture is decoration and it rots the day somebody adds a
household. The component takes a doc-shaped object and draws it —
nothing is hardcoded, including the number of boxes.

Two data sources, one renderer:

- the **real doc** from `GET /auth/fed`, which already returns nodes,
  households, tiers, pins, copies and spread — no new endpoint;
- a **fictional example doc** wherever teaching happens (*home, the
  shed, the cousin's*). The teaching picture cannot drift from the
  truth, because it is the truth renderer with made-up input.

### The morph, and where its data comes from

`flip` already accepts `dry_run: true` and answers with *what the next
state would be, without doing it*. That preview is rendered as prose
today. Feed it to the map and "what this would do" becomes a morph —
from truth, no new endpoint, and the page stops having to describe in
words a change it could simply show.

The other ceremonies get the same treatment as their previews land:
approving a join is `doc` → `doc + this node`; saving pins is `doc` →
`doc with these pins`. Both are already computable client-side from
the grant the admin is looking at, so the "after" is honest.

### Focus, not more diagrams

"Exactly what they need at exactly the right time" is not more
pictures. It is **subtractive emphasis**: the map takes a `focus` prop
and dims everything that is not part of the answer.

| Moment | Focus |
|---|---|
| `/app/fed`, standing still | nothing dimmed — the family |
| Approving a join | the box appearing, and its household |
| Moving a pen | the pen, and the two boxes it crosses |
| Pins | the pinned dataset's marks |
| Safety amber/red | one address's copies, and the gap |

### The marks

Six, total. Anything a seventh mark would say, say in a sentence.

| Thing | Mark |
|---|---|
| Box | a circle with a small window |
| Tier | the window: lit = holds the family key, can read what it keeps (member, root); dark = keeps everything, opens none of it (blind); root adds the pen nib |
| Household | its rounded plot on the street, tinted with the name's own hue, labelled small |
| Weight | radius, subtly; `0` = dashed outline (draining) |
| Mobile | hovers above its household's plot, dashed tether |
| Copies of a thing | filled dots low inside the boxes that hold it; a dashed empty socket is a copy that should be there and isn't |

The **tones** carry state only — `--tone-ok/warn/bad`, which never
rotate. Household hues carry **identity**, muted and never state: the
same FNV-1a → hue wheel the user marks spin (`UserImg`), so "home" is
the same colour on the map and in the ledger. Labels are always drawn,
never hover-only: this has to work on a phone.

### Layout is a pure function of the doc

The constraint that makes the morph mean anything, stated so it is not
violated later: **the same doc always draws the same picture, and
inserting a node moves the others predictably.** The picture is a
street: households ordered by name left to right, each a rounded plot;
boxes ordered by name within, standing on one ground line, every slot
the same width — an insertion slides its neighbours right by exactly
one slot and moves nobody before it. No force-directed settling, no
randomness, no jiggle. A node that jumps because the renderer
reshuffled has told the viewer a lie about a change that did not
happen.

### The motion budget

- Nothing loops ambiently. Motion happens on a **real transition** or
  an explicit *show me*, never as decoration.
- One transition at a time, under a second, and it settles.
- `prefers-reduced-motion` → cross-fade, no morph. Everything must
  read as a still.
- No JS at all must still leave a readable static picture.

## Where it appears

Ordered by value per byte. The component lives in `web/common` from
day one regardless of which page mounts it first.

**A. The `/app/fed` empty state.** The example map, small, right where
the page says your box is on its own. This is the exact moment the
decision is being made, and today it is a dead end with a button.

**B. The top of `/app/fed`, federated.** The real map, above the
`<dl>`. Turns `Copies: 3 across 2` into something you can see.

**C. `/app/fed/how` — the long form.** The narrative, the teaching
loop, and the vocabulary in context. This page **pays for itself by
shortening the ceremonies**: the custody theory moves out of
`NodeInvites` and the split-brain theory out of `Flip`, each leaving
one line and a link behind.

**D. The guest door, later.** A still of the example plus the trust
sentence — *"Your photos live on your boxes. Your cousin's box can
hold a copy it cannot read."* That is the best argument this project
has and it is currently said nowhere a guest can see it. The plan
rebuilds the guest door in its steps 2–3; the component embeds there
when it does — the page does not move, the component travels.

**Not:** a `?` tooltip per field, a modal, or a second copy of any of
this inside `Safety.svelte`. Safety **links** to the map — a view two
screens carry copies of is in the wrong place (plan, rule 3).

## The teaching loop

The one scripted animation, on `/how`. It is the same morph mechanism
driven by fictional docs, so it is not a special case:

1. A photo lands → sealed → copies placed in two households.
2. The shed's box goes dark → *1 copy, 1 household — not safe.*
3. The pool places a third copy at the cousin's → green.

Six seconds, no words. It teaches copies, spread, households, and why
a blind holder is useful, all at once. It plays when scrolled to, once,
with a replay control — not on a loop.

## What this refuses

- **A dashboard.** No throughput, no sparklines, no per-node health
  grid. The question is *where does my stuff live and what happens if
  a box goes away*, and that is one picture.
- **A force-directed graph.** Pretty, non-deterministic, and it
  destroys the morph.
- **A second visualization for any ceremony.** If a ceremony needs a
  picture, it needs the map with a focus.
- **Ambient motion.** A thing that moves when nothing changed teaches
  the eye to ignore it, and then it cannot report the thing that did.
- **A glossary.** The map's labels are the glossary. A term you have
  to look up is a term the picture failed to explain.
- **Reusing the dev-facing diagrams** (the overview graph in
  `docs/talebox_implementation.md`) — *entry union (D2)*, *CDC chunks*,
  *applied-set*. Right model, wrong audience, wrong vocabulary.

## Decided: root is not something a link can hand over

The mint form offers `root` as a tier you can grant with a link, and
`root.k` cannot travel over one. Approving writes a document saying
that box may sign, while the thing that lets it sign has to be carried
there by hand. Today the person learns this *after* the signature, in
the keys list under the approval — headed **What that box gets, and
how:** since 2026-09-07, when `family.k` started travelling (sealed to
the new box's node key, over the wire, FED-1); it was the "still owed"
list while nothing travelled, and `root.k` is the one line still owed.

So **root comes out of the picker**, and handing it over becomes its
own ceremony. This matches what actually happens: nobody grants root
to a box that joined five minutes ago. You retire a machine that has
run for years and promote one that has been a member for one. The
picker is left offering only what a link can actually deliver, and the
in-person carry gets a screen instead of a footnote.

### First, the vocabulary

**"Pen" is currently two things**, four lines apart in
`Federation.svelte`: the `<dt>Root key</dt>` block says *"The pen is
here"*, and the datasets block below it is titled *"Who holds which
pen"*. `Flip.svelte` is "Move a pen" and means the second one.

One of them has to give, and it is the root key: a pen is what
**writes**, which is exactly what dataset ownership is. So:

- **the pen** — who may write a dataset. `Flip` moves it, `Pins` says
  it never moves one, "Who holds which pen" lists them. Unchanged.
- **the root key** — what signs the document. Never called a pen
  again. Two strings carry the old sense and both change:
  `Federation.svelte`'s *"The pen is here."* and `NodeInvites.svelte`'s
  *"The pen isn't on this box."*

### The ceremony

`/app/fed/root`, a fourth button in Federation's ceremonies row:
**Hand over the root key**.

- **Offers only member-tier boxes.** Root implies member — a blind
  holder has no family key, so promoting one writes a state nobody
  wants. Same shape as `Flip`'s taker list, which already hides blind
  holders and says why.
- **Says the truth first.** Signing writes *"that box may sign"*; it
  sends nothing. You carry the secret yourself, in person, from the
  recovery kit — and until you do, the box is listed as a signer that
  cannot sign.
- **The safe path is a hand-over**, not an addition: this box stops
  signing as the other starts. That is one signer before and one
  after.
- **The dangerous path is a second signer**, and it is the same shape
  as `Flip`'s split brain — two boxes that can both sign epoch+1 are
  two constitutions with valid signatures on them. It gets the same
  treatment: an attestation, typed, and red.
- **The last signer cannot step down.** There is always at least one,
  the way there is always at least one super admin — a rule the panel
  already states in those words.

### What it costs

There is no cap-editing endpoint today: `admin_routes()` carries
`/fed/invites`, `/fed/joins`, `/fed/flip` and `/fed/nodes/{name}/pins`,
and nothing that changes a node's tier. This ceremony needs one.

It should be **ceremony-shaped, not a generic cap editor** — the house
pattern, and for a reason: a generic editor lets a client write states
nobody vetted (a blind holder straight to root, the last root demoted).
Something like `POST /fed/root/handover { to, keep_signing, dry_run }`,
with the same `dry_run` the flip endpoint already has, so the map's
morph works on it the day it lands.

**Built**, at exactly that shape: `Ceremony::handover` in
`slepau/auth/src/fed.rs`, mounted by `admin_routes()`. The four rules are
in its doc comment and each one is a refusal a family can read. The last
one is enforced by the *request shape* rather than a check — a taker is
required, so "step down" without somebody to step down to is not a thing
the endpoint can be asked for. It answers with a `HandoverPlan`, whose
`owed` field is the walk the signature cannot do, taken verbatim from the
same string the approve screen's keys list uses for `root.k`
(`root_carry`) — the one key that still never travels now that `family.k`
rides the wire (FED-1, 2026-09-07) under "What that box gets, and how:".

## Sequencing

**All seven are built.** (One later move: the ceremonies are no longer
separate pages — `Federation.svelte` fetches the doc once and mounts
`NodeInvites`, `Flip`, `Pins` and `RootKey` as sections of `/app/auth/fed`,
so "`/app/fed/root`" below means that section, and the only other
federation route is `/fed/how`.) What each one turned out to be:

1. **Root leaves the picker.** `TIERS` keeps all three — the badges and
   the approve dialog still name them — and gains a `by_link` flag the
   mint form filters on, so the tiers stay "said the same way
   everywhere". The "pen"/"root key" split lands in the same edit.
   Pays alone, and nothing below depends on it.
2. **The hand-over ceremony** — endpoint, then `/app/fed/root`
   (`RootKey.svelte`). The only step here that is not web-only. The
   page leads with what the signature *doesn't* do, and the
   second-signer path is behind a typed attestation, the way a flip
   this box can't fence is.
3. **`FedMap.svelte` in `web/common`**, static, doc in → SVG out. The
   geometry is `@utils/fed_map`, so the constraint that makes the morph
   mean anything is a test rather than a review note —
   `fed_map.test.js` holds the layout to "the same doc always draws the
   same picture, and inserting a node moves the others predictably",
   and to labels that never cross a mark. Mounted at the `/app/fed`
   empty state with the example doc (**A**) and at the top of the
   federated page (**B**).
4. **`/app/fed/how`** (`How.svelte`), prose + the example map. The
   custody theory left `NodeInvites` and the split-brain theory left
   `Flip`; each kept one line and a link, which is the whole of what
   this page was supposed to buy.
5. **The morph**, driven by `flip`'s existing `dry_run` — and by
   `handover`'s, which was built with one for this reason. Approving a
   join morphs too, computed client-side from the grant the admin is
   already looking at (`with_node`), because the whole change is in
   front of them. Pins were left alone: they are in the focus table,
   not in "where it appears".
6. **The teaching loop** on `/how`. It plays when scrolled to, once,
   with a *Show me again* control. The doc never changes across its
   three frames — only where the copies are — so a box going dark is
   its dot becoming a dashed socket plus the tone plus one sentence,
   never a seventh mark.
7. **The guest-door still** — `GuestFed.svelte`, a section on
   `home.html`. The page did not move; the component travelled, which
   is what `web/common` is for.

Each step is shippable alone and none of them block the shell work.

## Validation

- `agent web` per step.
- `yarn test` — `fed_map.test.js` is where "identical across two renders
  of the same doc" and "inserting a node moves the others predictably"
  actually live. Eyeballing cannot decide either one.
- The empty state and the federated page opened by hand against a real
  `dev up auth` — the map must be legible at phone width with labels
  on. Note that `auth` has to be **restarted** for the hand-over door
  to exist; a running dev lane is serving the binary it started with.
- `prefers-reduced-motion: reduce` set in the browser: every screen
  still says the same thing.
- Steps 4–5 verified under `app stack --bundled`, per `app/readme.md`
  — SVG and asset resolution differ on Tauri's protocol. **Still
  owed**: it needs a webview and a human, and nothing in the map uses
  an external asset (every mark is an inline path), so the risk is the
  page's, not the component's.
