# Notifications — the ping crosses the edge

Status: **built, 2026-09-07** — the transport, the resolver, the two
admin wakes, the desktop's stay-up and its attention budget; the
restore-drill row followed 2026-09-12. What is not built is named at the
foot (§Honest residue) and in promise 16's `pending`: the Android device
pass and iOS. How the family hears about the few
things worth hearing — on the desktop, on the phone, and eventually
through a pocket — without the node storing a single notification.
This is promise 16's transport ("the carrier learns when, never what")
and its audience resolver, plus the client half that composes and
budgets. It supersedes two earlier drafts: a client-side watcher (right
diff, couldn't wake anybody, couldn't see admin events) and a
notice-mailbox in a second sonnerie dir (could do both, and lied).

## The realization — a notification is not data

Every design that stores notifications — a mailbox, a feed, a
`notice_*` keyspace — stores a *derivation frozen at write time*: "Anna
shared X with John" plus the policy of who should hear it plus whether
they have. The moment the world moves, the stored row lies. The repo
already paid for this lesson once, in `chunk/src/ends.rs::conflicts_get`:

> The strip used to read `chunk_conflict` *log records* — wrong three
> ways at once: all-time (a resolved copy still counted), node-wide (an
> admin was nagged about copies the inbox wouldn't show them), and gated
> on `status:read` (the member who could actually resolve theirs never
> saw a number at all).

The fix there was not a better event store. It was deriving the answer
from **domain state**: the socket's `views/conflicts` folded to a count,
"zero again the moment the copies are dealt with." That is the whole
design, generalized:

**A notification is a projection** — of state the services already
maintain, onto one member's attention, gated by what their device
already knows. Nothing is stored, so nothing can go stale, leak a title
past a revocation, or need retention. And the question that prompted
this doc — how to keep notices distinct from the log without polluting
it — dissolves: the log gains zero keys, because notices never exist as
data anywhere.

## The stance — decided

- **The ping is the event.** `ResourceMessage { users }` is already a
  user-addressed "something of yours changed", resolved at the emitter
  by the only service that knows: chunk scopes `chunks` to
  `users_to_notify`. Nothing new invents events; the one gap is that
  the ping stops at the socket's edge.
- **The view is the content.** Every row of the plan's attention table
  has (or trivially grows) a user-scoped view that answers it with
  enough words to compose the sentence locally.
- **The device's cache is the seen-state.** The app already mirrors
  what it holds (`/talebox/ids`, cached views). *New* is a diff against
  that — the device-is-a-replica stance extended to attention.
- **Answerable items need no seen-state at all.** Resolving the
  conflict, approving the join *empties the view*, on every device at
  once, because the view is domain truth.
  `docs/anchor.md`'s rule ("an inbox item must be answerable") stops
  being taste and becomes mechanics. Only informational rows (shared
  with you, update available) keep a told-set, and a device-local one
  suffices.
- **The wake carries nothing — by construction.** A sleeping device is
  woken by an empty POST to an endpoint it registered. There is no body
  to compose because no notice exists to send. The privacy promise is
  not a discipline to audit; there is no code path that could break it.
- **The budget layers itself.** The node debounces wakes; the client
  coalesces bubbles and stays quiet when the window is in front; the
  views self-heal whatever was acted on. Nobody keeps an attention
  ledger.

```mermaid
flowchart TD
    C[chunk: a share lands] -->|ResourceMessage users| B[service's broadcast channel]
    A[auth: a join is booked] -->|wake directly| P
    V[vreji: safety turns red] -->|wake directly| P
    B --> S[live sockets - today's path, unchanged]
    B --> P[pusher: one more subscriber]
    P -->|empty POST, debounced| E[registered endpoints]
    E --> W[device wakes, connects]
    S --> D[re-request views, diff vs cache]
    W --> D
    D --> N[compose locally, budget, bubble]
```

## The projection contract — every row, one shape

| Row | The ping (emitter, audience) | The view | The diff | Clears by |
|---|---|---|---|---|
| Shared with you | `chunks` — chunk, the recipients (already scoped) | `views/notes` | id not in the mirror's `/talebox/ids`, not a pending create of ours, `owner != me` | told-set (informational) |
| Conflict copy | `chunks` — chunk, the authors (already scoped); own writes also arrive as `Event::Acked { outcome: Conflict }` | `views/conflicts` / `GET /chunk/conflicts` | count rose vs cached | **resolving the copy** — self-clears |
| A room turned unread | `conversations` / `conversations/<id>` — tavla, every member of the room | `conversations` (row `unread`, `last`) | a room this device already knew, now unread, not in front | **reading it** — self-clears with the watermark |
| Node awaiting approval | wake at the moment `redeem_node_invite` books the join — auth, `@supers` | `GET /auth/fed/joins` | a booking not cached | **approve/decline** — self-clears |
| Safety red (and amber 3+ days) | wake on a state *transition* — vreji, `@supers` | `GET /vreji/safety` | state worsened vs cached | **going green** — self-clears |
| Update available | none in v1 (below) | `GET /release/latest` | `version != env!("CARGO_PKG_VERSION")` | told-set (informational) |

The sentence's words all come off the view: the sharer is the row's
`owner`, the title its `title` prop, the verdict its worry line. Composition
is local, always.

**The chat row is the same shape, one row deeper** (`docs/tavla.md` §6). The
words come off `last` — `Lyra finished in Groceries.` when the box's own last
word is what turned the room unread, `Anna wrote in the kitchen.` when a
person's is — coalesced to one bubble per kind (`3 chats have new messages.`)
under one stable id, so a second replaces the first. `members` is what tells
the two apart: the box is in every room without being one of its people. It
keeps no told-set for the same reason a conflict copy keeps none — the
watermark *is* the seen-state, every device reads it, and a room that comes
back read clears the bubble it had. And the budget's floor is the device's own
memory of what it already knew: a row it never held is a dot, never a bubble,
which is what keeps a fresh install (and a laptop back from a week away) from
arriving as a storm (`docs/tavla.md` §5).
Composition is local, always.

One row is **withdrawn**, not quiet: *a question from the librarian*.
The settled design (`docs/kurji.md`, `docs/lanli.md`, re-dated
2026-09-08) refuses questions outright — no cards, no counts, nothing
to poll. The librarian's whole voice is one settle line on the home
screen per arrival, and a strip is not a bubble. Nothing here carries
lanli's stream; its pings stay unaddressed cache nudges, and the
pusher rightly ignores them.

One row deliberately quiet in v1:

- **Update available** gets no push: the desktop checks on `Online` and
  a slow ticker (it stays up now — see the client half), the phone
  checks on whatever wake it next gets, and the home island's strip is
  already the truth. A release is never urgent enough to spend a wake
  on.

**Restore drill due** landed 2026-09-12: the bin writes the
`node_drill` row at the end of a drill, `pulse` reads its newest
column-0 stamp, and a box that is due (never drilled, or a year silent)
tells the admins once beside the amber arm — a box that comes up due
waits out the same settling period a red does.

## The node half

### Endpoints ride device enrollment

`POST /auth/user/device` already exists — the app enrolls its signing
key at every login, auth records it against whoever the token names,
and grants it nothing (`DeviceEnroll { key }`,
`slepau/auth/src/ends/mod.rs`). It grows one optional field:

```jsonc
{ "key": "<hex>", "push": { "kind": "unifiedpush", "endpoint": "https://…" } }
// kinds: "unifiedpush" now; "webpush" (keys ride along) later; "apns" named, store-lane
```

No `push` field — or an explicit `null` on re-enrollment — means no
wake for that device, which is exactly today. The endpoint lives on the
user's device entry (capped by `DEVICES_MAX`, falls off with the key).

auth then publishes `keys/push.json` beside `devices.json` and
`revoked.json`, the pattern every slepau already reads with an mtime
cache, stale by at most a second (`slepau/auth/src/device.rs`):

```jsonc
[ { "user": "john", "role": "member", "endpoint": "https://…", "kind": "unifiedpush" }, … ]
```

`role` rides along because auth is the only service that knows
standings — so **the audience resolver promise 16 asks for is this file
plus ten lines in the pusher**: names resolve to their endpoints,
`@supers` and `@admins` filter on the word. The word and not a bool
because the two audiences are one ordered ladder: an admin's wake
reaches a super, a super's does not reach an admin. Both wakes this
system has are `@supers` — a box booked a join, safety turned red —
because both are the machine's business (`docs/auth_super.md`,
Decision 3). No service ever asks another service who someone is. The file holds bare endpoints, which are capability URLs — `keys/`
is already the folder with that duty, gitignored and owner-only.

### The pusher — `common/src/push.rs`

One small module, instantiated per service process (so the dev lanes,
where services are separate processes, work identically to the one
binary — which already registers every service's fanout on the ping
plane via `Slepau::with_resource`):

- `push::wake(audience)` — the primitive. Resolves the audience against
  `push.json`, POSTs an **empty body** to each endpoint on a task,
  logs delivery failures at debug and gives up (a wake is best-effort
  by definition; the socket and the next open are the truth).
- `push::subscribe(resource_tx)` — the adapter for socketed services:
  one more `resource_tx.subscribe()` beside the socket loops. A
  `ResourceMessage` with `users` becomes `wake(users)`; one without is
  a broadcast to sockets only (an unaddressed ping is a cache nudge,
  not news — lanli's shelf pings, for one, stay that way on purpose).
- **Debounce per device**: one wake per endpoint per window (5 min
  default, `PUSH_DEBOUNCE_SECS`). Collapsing is lossless — the push
  carries nothing, and the woken device fetches *all* its views. No
  event classes, no priorities: a conflict inside the window still
  arrives within minutes, and "must not be muted" is the client's rule
  about bubbles, not a latency guarantee.
- Emitters without a socket layer call `wake` directly: auth at the
  join booking (`redeem_node_invite` commits, then `wake(@supers)`),
  vreji's watcher below.

The vreji record for the whole feature is one key, `node_wake`
(node-record shape, count per audience kind) — the *fact that we
poked*, which is the log's business; who and why is not.

### The safety watcher — vreji grows a pulse

`safety::read` computes `Green | Amber | Red` on request; nothing
watched it over time (promise 15's pending said exactly this).
`slepau/vreji/src/pulse.rs` is the task that does. It recomputes on a
five-minute cadence, keeps the last verdict in memory, and on a
transition into `Red` — or on an `Amber` that has held three days,
measured on a clock a test can move — calls `wake(@supers)`. Whatever
socket this box is holding hears an unaddressed `safety` ping the same
moment, so a screen already open never needs waking; it carries
`hops: 1`, so it never crosses the wire, because every node computes its
own verdict and mine is not news for a peer's screen.

An edge, not a level: holding red costs nothing more, and red → green →
red tells again. The verdict a box *boots* with is the one case that
needed thinking about twice. Treating it as pure baseline — never news —
is what stops a crash loop becoming a phone that buzzes every five
minutes, but it also swallowed the case the row exists for: a box that
powers on already red, because the disk degraded while it was off, with
nobody ever told. So a boot verdict earns **patience, not silence** — it
waits three ticks of held red and then rings. This closes promise 15's
"no trigger to assert" leg with the same stone.

## The client half

A projection still needs a live process on the desktop, so the shell
learns to stay up; everything else is composing and holding its tongue:

- **Stay up**: `CloseRequested` → `prevent_close()` + hide;
  `ExitRequested { code: None }` → `prevent_exit()`; a tray with *Open
  Talebox* / *Quit* (`tauri` feature `tray-icon`). No tray, no hiding —
  an app you can't find and can't stop is worse than one you reopen.
  This alone keeps the session renewed (D7 needs a process at the
  cliff), the mirror fresh, and the journal draining overnight.
- **Compose + budget** (`app/src-tauri/src/notify.rs`): fed by the
  pings the core already pumps (`core.rs::pump`), it re-requests the
  row's view, diffs against the cache, and speaks. The mirror walk
  (`resync_walk`) gains a `chunks`-ping trigger (debounced 2 s) and
  returns its diff — new foreign ids — which also keeps offline reads
  fresh while the window is hidden.
- **The budget**: told-set for the two informational rows only,
  persisted at `nodes/<slug>/notices.json`; coalesce 2 s per kind
  (`3 notes shared with you.`), one stable notification id per kind so
  a second replaces the first; **in front means quiet** (visible +
  focused → mark told, say nothing); signed out says nothing; failures
  say nothing ever — no "couldn't check" bubble.
- **Delivery**: a `Deliver` trait — `Native` (`notify-rust`, Rust-only,
  the ACL stays `core:default`), `Recorded` (`app_headless` prints
  `{"event":"notice",…}`, which is how `test app` asserts the budget),
  `Quiet` (mobile foreground, no D-Bus). A click emits
  `talebox://open {path}`; the bridge clicks an `<a href=path>` so the
  shell's delegator runs `navigate()` *and* `show()` — the
  cross-island rule. Paths are the shell's own (`island_prefix`:
  `/app`, `/app/chunk/conflicts`, `/app/chunk/<id>`), built in Rust
  and pinned by a test, since the bridge is an init script and can't
  import `app_href`.

### The phone — wake, fetch, speak, sleep

The app registers a UnifiedPush endpoint when a distributor app is
present (the family's own ntfy, or any UP distributor — this is the
de-googled path; an FCM-bridged distributor is the member's choice,
never ours). The UP receiver (small Kotlin, the one platform piece)
starts the core briefly: connect → `Online` → views re-requested → diff
→ a local notification through the OS channel → sleep. No foreground
service, no sticky notice, no socket held: the *node* holds the state,
the wake is a doorbell. No distributor installed → no wake → everything
still catches up on open, exactly as today. iOS is the store lane's
vendor either way and stays named-deferred.

The wake is not the only thing that has to stay quiet on a phone: the share
that rings the doorbell pings the socket in the same breath, and a live app
that ran the projection on the ping's way past would mark the told-set and
leave the wake with nothing to say — the phone going silent about exactly
the thing it was woken for. So off the desktop a ping walks the mirror and
says nothing (`notify::SPEAKS_FOR_ITSELF`); the OS channel is the only
voice there, and the doorbell is what rings it.

### The voice

`first_boot.rs` is the reference; a notification is its tersest form.
Title one sentence with a full stop; body one more or nothing; no ids,
no counts of bytes.

| Kind | One | Many |
|---|---|---|
| Shared | `Anna shared a note with you.` | `3 notes shared with you.` |
| Conflict | `Groceries came back as a copy.` — body `Yours and Anna's, side by side.` | `2 notes came back as copies.` |
| Chat | `Lyra finished in Groceries.` — `Anna wrote in the kitchen.` | `3 chats have new messages.` |
| Join | `A new box wants to join.` — body `tuvok is waiting for your yes.` | |
| Safety | the worry line `safety.rs` already writes | |
| Update | `Talebox 0.7.9 is out.` — body `You're on 0.7.8.` | |

## What this refuses

- **A notice store, anywhere** — not in the log, not beside it. Stored
  notices are frozen derivations; `conflicts_get`'s comment is the
  precedent. This is also why the log-pollution question has no
  remainder: zero new keys (`node_wake` aside, which is a fact about
  the box), the closed prefix set stays closed, vreji stays the
  caretaker's room.
- **Content in a push** — impossible rather than forbidden: the sender
  has no body parameter. The test pins the request shape.
- **A notifications door on vreji** — the feed *is* the existing views;
  a `/vreji/notices` would be the mailbox wearing a hat.
- **FCM/APNs as the default lane** — UnifiedPush first, the family's
  own distributor recommended; vendor lanes only where the platform
  leaves no floor (iOS).
- **A foreground service for this** — wake-fetch-sleep needs none. If
  a *live* phone wire is ever wanted (instant sync, not notification),
  that is its own design with its own battery bill.
- **Browser push** — the browser is the guest door. A connected tab
  already hears pings; the *open tab's* half — the title's count, the
  favicon dot, and a Web Notification where the browser allows one and the
  tab is hidden — landed with the chat row (`docs/tavla.md` §6,
  `web/apps/tavla/lib/{notices,tab}.js`), and asks for no permission it was
  not given. Browser *push* (SW + vendor push services) is not v1.

## Files

| Path | Change |
|---|---|
| `slepau/auth/src/ends/mod.rs` | `DeviceEnroll` gains `push`; enrollment stores it |
| `slepau/auth/src/device.rs` (or sibling `push.rs`) | publish `keys/push.json` beside `devices.json` |
| `common/src/push.rs` | new: `wake`, `subscribe`, debounce, the empty POST |
| `slepau/{chunk,kurji,tavla}/src/serve.rs` | one line each: `push::subscribe(resource_tx.clone())` |
| `slepau/auth/src/ends/fed.rs` | `wake(@supers)` at the booking |
| `slepau/vreji/src/safety.rs` | the transition watcher, clock injectable |
| `app/src-tauri/src/{lib,tray,notify}.rs` | stay-up + tray; compose/budget/deliver |
| `app/src-tauri/src/core.rs` | ping hooks; `resync_walk` returns its diff |
| `web/apps/tavla/lib/notices.js` | new: the chat row's budget — the sentence, the window, the knew-it floor |
| `web/apps/tavla/lib/tab.js` | new: the tab's voice — count, favicon dot, a hidden tab's Web Notification |
| `web/apps/tavla/lib/link.js` | new: a room in the address bar (`/app/tavla?c=<id>`), what a click opens |
| `app/src/bridge.js` | `talebox://open` → `<a>` click |
| `app/pkg/` | Kotlin UP receiver (Android), `.desktop` autostart entry |
| `docs/promises.toml` | 16: transport + resolver land, `pending` shrinks to the clock rows + iOS; 15: the watcher unblocks the amber leg |
| `app/TO_FIX.md` | the notifications verdict gains a pointer here; the phone's "Never, until background work exists" is *answered* — the work is a wake, not a service |

## Testing — cost-ordered

| Layer | What | Where |
|---|---|---|
| Unit (seconds) | pusher: audience resolution from a fixture `push.json`, `@supers`/`@admins` filtering, debounce window, **the POST has no body** (a recording endpoint asserts `content-length: 0`); auth: enrollment round-trips `push`, `push.json` written, capped with devices; client: told-set once-per-thing, rise-only, coalescing, in-front suppression, the walk's diff, the shell paths pinned to `island_prefix` | each crate |
| `tests/it` (seconds per suite) | a booking wakes a local endpoint listener as `@supers` and an approve clears the joins view; a safety transition wakes once, holding red wakes zero more | `slepau/talebox/tests/it/` |
| Headless lane (`test app`, minutes) | Anna shares → John's `app_headless` prints one `notice` and a re-edit prints none; a stale-base write → `conflict` notice; resolving zeroes `views/conflicts` with no further notice | `web/e2e/shell.test.js` |
| Device checklist (nothing provable at a desk) | UP registration against a real ntfy; a wake with the app killed; the OS channel's bubble; a click landing on the inbox; battery over a week of family-normal traffic | `app/TO_FIX.md` list |

## Sequencing — each step pays alone

1. **The desktop stays up.** Tray, hide-on-close, `prevent_exit`.
   Pays alone: D7 renewal and the mirror run overnight. **Done**
   (`app/src-tauri/src/tray.rs`) — and no tray means no hiding, so a
   session with no status area still quits on a close.
2. **Compose + budget on the client, pings-only.** `notify.rs`, the
   walk's diff, `talebox://open`. Pays alone: a running desktop
   speaks — shares, conflicts, updates — with zero node changes.
   **Done** (`app/src-tauri/src/notify.rs`). One correction on the way:
   the click's path for a note is `/app/chunk/edit/<id>`, not
   `/app/chunk/<id>` — chunk's island router has no route for a bare id,
   so the notice would have opened the island on an empty page.
3. **Endpoints + pusher.** Enrollment field, `push.json`,
   `common::push`, `subscribe` in the socketed services. Pays alone:
   any registered device is woken by the events that already ping.
   **Done.** The `subscribe` lines live in each service's `serve.rs` and
   deliberately *not* in `Slepau::with_resource`: every service calls
   that in both the one binary and the dev binaries, so a subscribe there
   would put a second receiver on the same channel and wake every
   addressed ping twice.
4. **The two admin wakes.** auth's booking, vreji's watcher
   (clock-first). Pays alone: closes promise 16's join row and
   unblocks 15's amber leg — "nobody stares at a first-boot spinner"
   becomes assertable. **Done** — `post_join` wakes after the commit, so
   an admin is never sent to look at a booking that isn't there yet.
5. **The Android receiver.** The Kotlin UP glue, wake-fetch-speak.
   Pays alone: the phone in a pocket hears the doorbell. **Done** — the
   Kotlin lands and everything above the JNI door is asserted; the
   on-device proof rides Phase 9's device pass, because there is no NDK in
   the build loop and none of the Android half compiles here.
6. **Docs close.** Promises 15/16, TO_FIX pointers, `atlas render`
   if links moved.

## Honest residue

- **First sync suppresses** — everything is "new" then; the baseline
  walk marks told without speaking.
- **Informational rows may be said once per device** — the told-set is
  device-local by design; for "few and chosen" events that is
  acceptable, arguably correct.
- **A wake is best-effort** — a dead distributor or a dropped POST
  means the device learns on its next open, which is exactly today's
  floor. Nothing retries hard; the truth is in the views.
- **The endpoint host learns timing** — one POST per debounce window
  per event burst. A family hosting its own distributor keeps even
  that at home; the payload is empty either way.
- **"Amber 3+ days" and the restore drill landed with the clock**; the
  drill needed a record first (`node_drill`, 2026-09-12).
- **A cold phone wake hears no chat rooms.** Tavla's sidebar rides a
  *carried* connection (`core::TAVLA_STREAM`), and a wake that brings up the
  primary alone (`Shell::start_alone`) has nowhere to read it from: the
  doorbell rings for shares, conflicts and releases, and the chat rows arrive
  on the next open, as dots. A phone with the app *running* hears both.
- **A federated household can poke one endpoint twice.** A `Ping` carries
  `users`, so a peer's ping wakes local registrations — which is right,
  and is what makes a write at north reach a phone registered at south.
  But an op-log replay puts the same device record on every box, so once
  both have rebooted, one shared write can ring one phone from two boxes:
  two POSTs, no bodies, each box's own five-minute window. Named rather
  than fixed — de-duplicating would need cross-box wake state, which
  costs more than the thing it saves.
- **Endpoints ride the spine and the pool.** `Op::DeviceEnroll` carries
  the whole user record, so a registration lands in redb and in sealed
  heads, exactly as the argon2 password hash already does. Consistent, and
  worth a deliberate decision if `push.json`'s "capability file, never
  committed" discipline is ever meant to reach that far.
- **`push.json` is a capability file** — treated like `devices.json`:
  `keys/`, owner-only, never committed, rotated by re-enrollment.
