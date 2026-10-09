# Auth — the session that renews itself, and the standing it keeps (plan)

**A plan, and an open question.** Nothing here is built, and the owner left
the decision for later (2026-10-05): *this one's hard.* What the file holds
is the research — the fact, why it is the way it is, what it costs, and every
shape considered with its honest price, so the next person starts where this
stopped instead of at the beginning.

`docs/auth_super.md` owns the standings themselves and `docs/family_client.md`
owns the session in the client core. This one owns the seam between them: what
a *renewal* may carry.

## The fact

`slepau/auth/src/refresh.rs` mints every renewed session as a **plain
member**, whatever the requester held before. Its own section says it:

> `admin` and `super` are decided by a password at a door, never by a pocket:
> a refresh mints a plain member session, whatever the requester held before.
> The admin door costs a login, as it should.

The code is one line — `answer`'s
`ends::mint(record, &user, &db.claims, Role::Member, db.max_age)`, commented
"A plain member session: standing is a password's to say" — and
`ends::mint_with` refuses to copy the role even from the member's own claims:
*"'role' is decided by the login, never copied"*.

Both roads reach that one `answer`: the pocket (`Refresh::mint`) and the door
(`POST /auth/refresh`, `ends::refresh`). And the client walks it as a matter
of course — `client/src/conn/renew.rs::due` asks when a session is near its
cliff, `refresh_ahead` being half its life, at most two days. So this is not
an edge case: a super's phone and a super's laptop cross it routinely.

The member's standing is otherwise a **fact on the box**: `User.role`
(`slepau/auth/src/user/mod.rs`) plus the grants the token unions from the
claims (`ends::mint_with`'s `caps`). Only the *session* is capped.

## What that costs

The person who runs the household silently becomes a member on their daily
device the first time its session renews — no notice, no explanation, and the
doors that need standing simply refuse until they sign in with a password
again. The mint is recorded (`answer`'s `record_session`, with `via`), but
nothing tells the person, and nothing on screen explains the refusal.

## Why it is there

A renewal's proof is the **device key**, and that key is 32 bytes in a plain
file (`client/src/secret.rs::DeviceKey::open` — the app's private dir on
Android, the app data dir on a desktop). A file can be copied.

A renewing session that carried standing would make that file a **permanent
super**: elevation stealable by copying one file, never asking for a password
again, and lasting as long as the key stays enrolled. The cap holds the blast
radius at "read and write as that member" — which is what a copied key
already grants, and no more.

## The three dials

It reads as one impossible trade only because three questions are welded
together:

1. **how long a password's word lasts** — today: until the session's cliff.
2. **what that word buys** — today: everything, or nothing at all.
3. **how copyable the device key is** — today: completely.

The policy answers 1 and 2 with "nothing" at once, which is why every
alternative feels like a hole.

## The shapes considered

| | shape | what it buys | what it costs |
|---|---|---|---|
| **A** | **The cap, made loud** — mint member, and say so: the app knows the minted role, greys the super doors, offers "sign in again" | the demotion stops being a mystery | nothing structural; it is a notice, not a policy |
| **B** | **Mint the roster's role** — one line, `User.role` is already the box's fact | the obvious behaviour | a copied key is a permanent super (needs **G** to be defensible) |
| **C** | **Per-action password** — the token stays plain; a super door asks for the password when it is used | nearest to the doctrine as written | the most typing, and the door has to learn to ask |
| **D** | **A standing window** — at a password login the box writes, per **device**, `standing = {role, until: login + N}`; renewals keep the role until it lapses, then member | a bounded blast radius (the theft's value decays) | needs a new row (device or fact), and a clock the box owns |
| **E** | **The keeper marks their devices** — the device row grows a `keeper` marker set at a password login; only marked devices keep standing | choice instead of time; the phone left in a taxi is not marked | an enrollment step, and a way to unmark |
| **F** | **Split what standing buys** — renewals keep the narrow grants (`caps`: people, invites, photos); record-shaping acts (pen moves, revokes, resets) need a login | the daily device keeps what is used daily | a claim vocabulary to draw, and doors to re-sort |
| **G** | **Make the key uncopyable** — mint it in the Keystore with `setUserAuthenticationRequired(true)` on Android, TPM/Keychain where the desktop has them, today's file as the fallback | removes the threat the cap defends against | platform code per platform; the fallback keeps the hole on boxes without one |
| **H** | **Elevation in memory, never on disk** — the renewing token stays plain, plus a second, deliberately **non-renewable** elevation token minted only at a password door, held in memory and gone on lock or restart | disk holds nothing precious; *standing is a password's to say*, literally | one sign-in per day (or per unlock, paired with G); a second token to hold and expire |
| **I** | **A periodic "keep keeper powers on this device?" tap** | an audit signal a silent key can't produce | a tap is not a secret: worth it as a notice, never as the gate |

## Where it stands

Two shapes fit a person's own phone and desktop — where somebody is there to
sign in — and two fit an unattended **mount**, where nobody can type:

- **Phone and desktop:** **H**, with **A** riding along (the demotion should
  never be discovered by a button not working). If a bound on the elevation's
  life is wanted beyond lock/restart, **D**'s window is its clock.
- **Mounts:** **D** (time) or **E** (enrollment). A mount cannot type a
  password, so its standing has to come from the login that enrolled it.
- **The phone's real fix, whenever it is worth the platform work:** **G** —
  once the key cannot leave the device, **B** stops being reckless and the
  cap becomes superstition.

**Not on its own:** **B** without **G**, and **I** as a gate. And not
"silence it quietly": the cap is at least *stated*, in `refresh.rs`'s own
doc — the failure here is that nobody is told, not that nobody decided.

## What would settle it

- Does an Android Keystore key with `setUserAuthenticationRequired(true)`
  fit the client's `DeviceKey` seam (`client/src/secret.rs`), and what
  happens on the boxes with no such store? *(unverified — decides whether G
  is a phone fix or a second code path)*
- Does a password change, a device revoke, or a member reset already drop an
  enrolled key? That is what bounds **B**'s worst case. *(unverified:
  `revoke::accepts` is a watermark over sessions, and `device.rs` clears a
  revoked member's devices — the interaction with a *password* change was not
  traced)*
- Where would a second, non-renewable token live client-side, given the app's
  own token store is `client/src/secret.rs`'s file? **H** is only cheap if
  "in memory" is a real option in both clients. *(unverified for the Tauri app
  and the web)*
