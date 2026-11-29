# Notifications — the ping crosses the edge

Status: **built, 2026-09-07** — the transport, the resolver, the two
admin wakes, the desktop's stay-up and its attention budget; the
restore-drill row followed 2026-09-12. The chat row's **per-device
watermark**, its **one bubble per room**, the **buzz once per unread
spell** and **read-withdrawal** landed 2026-10-08 (the owner's ruling);
what was an "announced set" before is named in "The budget" as the lie
it was. **The bubbles now look and read like notifications** (2026-10-09):
a chat bubble is a `MessagingStyle` under each speaker's own name with the
room's **last few messages**, one **group per kind** with a chat summary
(so the update bubble stands apart from a chat burst), the update reminds
**once a week** while the build is behind, and a picture the wake fetched
shows on the bubble, and a room's bubble carries a **`Mark as read`** action
— the member's own write, straight at `/seen` (2026-10-08) — and a **`Reply`**
action, whose typed words ride the plain message door and are queued durably
when the phone has no wire (2026-10-09). What is not
built is named at the
foot (§Honest residue) and in promise 16's `pending`: the Android device
pass and iOS. How the family hears about the few
things worth hearing — on the desktop, on the phone, and eventually
through a pocket — without the node storing a single notification.
This is promise 16's transport ("the carrier learns when, never what")
and its audience resolver, plus the client half that composes and
budgets. It supersedes two earlier drafts: a client-side watcher (right
diff, couldn't wake anybody, couldn't see admin events) and a
notice-mailbox in a second sonnerie dir (could do both, and lied).

**A notification is a projection** — of state the services already maintain,
onto one member's attention, gated by what their device already knows. Nothing
is stored, so nothing can go stale or leak a title past a revocation, and the
log gains zero keys. The **ping** is the event, the **view** is the content, the
device's own memory of what it has seen is the seen-state — its cache, or the
chat row's own **watermark** where a live cache cannot serve (the chat row,
"The budget").

**The sound's own card is not one of these.** The phone's media notification is
`NowPlaying.kt`'s, not `notify.rs`'s: one `MediaSession`, one `NOTICE` id, and
the page is the player. **The card is the room's, not one element's** — the words
and the arrows come from `web/common/stores/card.js::card_of`, which folds the
bar while a screen stands (the song, the film, the picture over either) and the
hand's own element when none does, so a locked phone cannot name a paused sound
the television is not playing. The card is an accessory that never stops a
sound, and its transport keys go back to the page's own handler table
(`MediaSession.Callback` → `talebox://media` → `stores/sound.js::handlers`),
never pressed in Kotlin. None of its words are the node's — they are the page's
state, whole — so it is not a row of the contract below and keeps no seen-state.
**Its picture is composed from the record**, where the id still is: a caller
that hands `stores/sound.js::play` only an id (the album queue's `queue.js:68`)
gets the record's own ladder rung (`@utils/media::poster_at` — the waveform of a
sound, the `ss=1` still of a film), and `stores/bridge.ts::artwork_url` puts the
shell's credential-free loopback origin in front of it, so `NowPlaying.kt`
fetches it with no cookie. An empty `artwork` is never fetched: a card without a
face is a card, a broken one is not.
The device pass it still owes (no flicker across pause→play, the paused
`mediaPlayback` claim on Android 14+) is in `app/TO_FIX.md`, "The sound's own
card".

## The projection contract — every row, one shape

| Row | The ping (emitter, audience) | The view | The diff | Clears by |
|---|---|---|---|---|
| Shared with you | `chunks` — chunk, the recipients (already scoped) | `views/notes` | id not in the mirror's `/talebox/ids`, not a pending create of ours, `owner != me` | told-set (informational) |
| Conflict copy | `chunks` — chunk, the authors (already scoped); own writes also arrive as `Event::Acked { outcome: Conflict }` | `views/conflicts` / `GET /chunk/conflicts` | count rose vs cached | **resolving the copy** — self-clears |
| A room turned unread | `conversations` / `conversations/<id>` — tavla, a **socket ping for every member** of the room (the writer's own devices and a caught-up member included, or a ghost never dies and a second tab never moves), and a **wake for the room but the write's author** and **but a member whose own seen already covers the newest word** — and **no wake at all while a turn is answering** (its intermediate saves are socket-only, `wake: false`) | `conversations` (row `unread`, `updated`, `last`) | a room **unread at a `Summary::updated` this device has not announced** | **saying it** — one bubble per room, under the room's own id; a later message in the spell updates it silently; **reading it** takes the bubble down everywhere (the watermark is forgotten, the node rings the member's other devices so each withdraws its own) |
| Node awaiting approval | wake at the moment `redeem_node_invite` books the join — auth, `@supers` | `GET /auth/fed/joins` | a booking not cached | **approve/decline** — self-clears |
| Safety red (and amber 3+ days) | wake on a state *transition* — vreji, `@supers` | `GET /vreji/safety` | state worsened vs cached | **going green** — self-clears |
| Update available | none in v1 (below) | `GET /release/latest` | `version != env!("CARGO_PKG_VERSION")` | told-set, keyed by the version **and the week** — once a week while the build is behind (`notify::REMIND_EVERY`) |

Words come off the view — the sharer is the row's `owner`, the title its `title`
prop — and composition is local. Answerable rows *empty the view* when answered,
on every device at once; the informational rows keep a told-set, and the chat
row keeps a **watermark** of its own (below).

**The chat row is the same shape, one row deeper and one bubble wider**
(`docs/tavla.md` §6): words off `last` — the box's own word, or a person's — with
`members` telling box from person. It is **one bubble per room, under the room's
own id** (`talebox-chat-<room>`), never one per kind: a second room's bubble must
not replace the first, and one room's must be takeable down without the others. A
room is announced when its row is unread at an `updated` this device has not
announced; a later message in the same spell is a silent text update; **reading
it takes the bubble down, everywhere**. There is no "first look says nothing"
seed: a device that has never met a room announces it like any other
(`docs/tavla.md` §5).

One row is **withdrawn**, not quiet: *a question from the librarian* — the
settled design (`docs/kurji.md`, `docs/lanli.md`) refuses questions outright, and
the librarian's whole voice is one settle line per arrival off `GET /kurji/librarian`.
Its pings stay unaddressed cache nudges.

**Restore drill due**: the bin writes the `node_drill` record at the end of a
drill and `pulse` reads its newest column-0 stamp — a box that is due (never
drilled, a year silent) tells the admins once.

One row is deliberately quiet in v1: **update available** gets no push — the
desktop checks on `Online` and a slow ticker, the phone on its next wake, and the
home island's strip is already the truth. It is said **once a week** for as long
as the build is behind and then silent for another week: the week rides the
told-set key (`update:<version>:<week>`, `notify::newer`), so there is no clock
and no second state.

## The node half

### Endpoints ride device enrollment

`POST /auth/user/device` already exists (`DeviceEnroll { key }`,
`slepau/auth/src/ends/mod.rs`) — the enrollment of a device's signing key, which
grants that device nothing. It grows one optional field: `{"key": "<hex>",
"push": {"kind": "unifiedpush", "endpoint": "https://…"}}` — kinds
`unifiedpush` now, `webpush` (keys ride along) later, `apns` named and store-lane.

No `push` field — or an explicit `null` on re-enrollment — means no wake for that
device, exactly as today; the endpoint rides the device entry, capped by
`DEVICES_MAX`. auth publishes `<home>/push.json` beside `devices.json` and
`revoked.json`, a row per registration — `{user, role, endpoint, kind}` — under
the mtime cache every slepau reads them with (`slepau/auth/src/device.rs`).

`role` rides along because auth is the only service that knows standings, so
**the audience resolver promise 16 asks for is this file plus ten lines in the
pusher**: names resolve to their endpoints, `@supers` and `@admins` filter on the
word, one ordered ladder where an admin's wake reaches a super and a super's does
not reach an admin. Both wakes here are `@supers` (`docs/auth_super.md`, Decision
3).

### The pusher — `common/src/push.rs`

One small module, instantiated per service process, so the dev lanes and the one
binary send identically:

- `push::wake(audience)` — resolves the audience against `push.json`, arms each
  endpoint's wake for the quiet period, and POSTs an **empty body** from the
  task that leaves once the burst settles, logs failures at debug and gives up:
  a wake is best-effort, and the socket and the next open are the truth.
- `push::subscribe(resource_tx)` — the socketed services' adapter: one more
  subscriber beside the socket loops, deliberately not in `Slepau::with_resource`
  (a second receiver on the channel would wake every addressed ping twice).
  `users` becomes `wake(users)`, **minus the ping's author** when it carries one:
  a wake for your own write is a wake that can say nothing; no `users` broadcasts
  to sockets only, an unaddressed ping being a cache nudge.
- `push::settle(audience, room)` — **a read landed.** An endpoint with a wake
  still waiting out its burst *for that room* has it **cancelled**: the device was
  never told about the message, so there is no bubble to take down and no reason
  to ring it. Any other pending wake is left alone, and an endpoint with no
  pending wake for the room is rung — a bubble that went up before the read has
  to come down. Half of the owner's rule; the other half is `view::due`, which
  leaves a member who has already read out of a *write's* wake at the emitter
  — the socket ping still names them, carried as `caught_up`
  (`slepau/tavla/src/socket.rs::ping_room`).
- **The window is the reader's grace.** The client's own seen mark is debounced
  about a second (`web/apps/tavla/lib/read.js::MARK_DELAY`) and the pusher dials
  five seconds after the write (`DEBOUNCE_SECS`), so a member who is looking when
  the message lands has marked it before the wake leaves and is never rung at
  all. The ordering is load-bearing and pinned by a cell (`common/src/push.rs`
  `the_node_window_outlasts_the_clients_mark`): if the window were shorter than
  the mark delay the member would see a bubble appear and vanish.
- **A trailing collapse per device** — a ping arms that endpoint's wake for a
  quiet period (5 s default, `PUSH_DEBOUNCE_SECS`), and every ping behind it
  re-arms the same wake forward (`common/src/push.rs::owed`), so a burst is one
  dial that leaves once the endpoint settles. A wake is **delayed** by this
  window, never **dropped** by it: the last event of a burst is inside it, and a
  chatty endpoint rings at a cap (`REARMS`) rather than waiting forever. The
  push carries nothing, so doubling up tells no one anything — no event classes,
  no priorities.
- **A turn in flight arms no wake.** A turn answering saves each step as it
  lands — a tool call, a step's thinking, a partial burst — and each save pings
  the room's **sockets** so a live desk refetches and the chips move. But the
  answer is not said yet: the ping is marked `wake: false`
  (`conversation::save_conversation_quiet`, `proxy::TurnState::save_step`), the
  pusher resolves nobody (`common/src/push.rs::news`), and **no phone is rung**.
  The wake is the answer's — the armed ping the turn's own end makes, once it
  stands. A burst of a turn's saves is not one dial that left early; it is one
  dial, when the answer lands (the owner's report: an early notification while
  Lyra was still calling tools, or at the end of a reasoning block).
- Emitters without a socket layer (`redeem_node_invite` after the commit, vreji)
  call `wake` directly. The feature's vreji record is one key, `node_wake`, count
  per audience kind — the *fact that we poked*, which is the log's business.

### The safety watcher — vreji grows a pulse

`safety::read` computes `Green | Amber | Red` on request; nothing watched it over
time (promise 15's pending). `slepau/vreji/src/pulse.rs` recomputes on a
five-minute cadence, keeps the last verdict in memory, and on a transition into
`Red` — or an `Amber` held three days, on a clock a test can move — calls
`wake(@supers)`, while the box's own socket hears an unaddressed `safety` ping the
same moment (`hops: 1` keeps it off the wire). It is an edge, not a level: holding
red costs nothing more, and red → green → red tells again. A boot verdict gets
**patience, not silence** — three ticks of held red, then it rings.

## The client half

A projection still needs a live process on the desktop:

- **Stay up**: `CloseRequested` → `prevent_close()` + hide; `ExitRequested
  { code: None }` → `prevent_exit()`; a tray with *Open Talebox* / *Quit* (`tauri`
  feature `tray-icon`). No tray, no hiding. This keeps the session renewed (D7
  needs a process at the cliff), the mirror fresh and the journal draining.
- **Compose**: `app/src-tauri/src/notify.rs`, fed by the pings the core already
  pumps (`core.rs::pump`), re-requests the row's view, diffs against the cache and
  speaks. The mirror walk (`resync_walk`) gains a `chunks`-ping trigger (debounced
  2 s) and returns its diff — new foreign ids — keeping offline reads fresh while
  the window is hidden. The chat row is the exception, and only in *what it diffs
  against*: its own memory, because its rise is the one the mirror has already
  swallowed (see The budget).
- **Delivery**: a `Deliver` trait — `Native` (`notify-rust`, Rust-only, ACL
  `core:default`), `Recorded` (`app_headless` prints `{"event":"notice",…}`, how
  `test app` asserts the budget), `Quiet` (mobile foreground, no D-Bus). The
  desktop says on a thread of its own: a sentence can be composed inside a tokio
  task (the doorbell's two-second window) and `notify-rust`'s D-Bus call is
  std-blocking — and zbus's bridge may want a runtime of its own, which a
  `block_on` from a tokio worker answers with *Cannot start a runtime from
  within a runtime*. `Native::deliver` therefore hands the notice to one
  long-lived thread that owns no reactor (`notify.rs::tell`), which is also what
  keeps a `clear` and the bubble behind it in the order they were delivered. A
  click emits `talebox://open {seq, path}` **and stores it** beside that `seq`
  (`notify::open`); the bridge clicks an `<a href=path>` so the shell's
  delegator runs `navigate()` *and* `show()` — the cross-island rule. The store
  is the cold start's other door: a tap that *launched* the app lands before any
  page is listening, and Tauri replays no event to a listener that was not
  registered yet — so `bridge.js` takes the stored path once at load
  (`open_current`) and the `seq` makes the warm emit and that read apply exactly
  once between them.

### The budget

Device-local, and the whole budget besides the pusher's trailing window:

- a told-set at `nodes/<slug>/notices.json`: the two informational rows, and the
  chat row's own **watermark** (`notify::Told`, `Kind::Chats`) —
  `chats:<room>:<updated>` for every `Summary::updated` this device has
  announced. **A watermark, not a set**: a room is news when its row is unread at
  a stamp this device has not announced, so a second message in a spell is a
  silent update to the bubble already up, and reading the room (which forgets
  every stamp for it) makes the next message the spell's first again. `forget`,
  `keys` and the "has this device looked" sentinel are gone, and with them the
  lie that a room could be silent because *another* device knew it. It is still
  **not the mirror**, and that is the fix this row needed: a live app's own socket
  walks the mirror milliseconds after a message, so the rise a wake was rung for
  is the cache's own present by the time the wake reads it. The mirror is what the
  *process* knows; this is what the *member* has been told. (`/seen` still reaches
  the look — `slepau/tavla/src/ends.rs::post_seen` — now so the member's other
  devices are rung to withdraw their own bubble, not to re-arm this one);
- **one bubble per room, and a buzz once per spell.** Every other row coalesces
  2 s per kind and stands under one stable id, so a second replaces the first; the
  chat row is one bubble per room under `talebox-chat-<room>` (stable across
  restarts), and `notify::Item::alert` is false for every message after the
  spell's first — `Notices.kt` posts those with `setSilent(true)` and
  `setOnlyAlertOnce(true)`, so the text updates and the shade shows it without a
  second sound. **A phone can promise no more than that**: the platform owns the
  sound, and a member who has turned Talebox down in Settings hears nothing at
  all — the count in logcat says which silence it is. The rooms share one
  **group** with a silent summary; every other kind has its own group, so an
  update is never swallowed by a chat burst;
- **reading takes the bubble down, everywhere.** The look answers both halves —
  the rooms risen and the announced rooms now read — and a read is withdrawn
  under the room's own id (`notify::Notice::clearing`). **A withdrawal is
  consumed only where the look can speak** (`notify::Notify::spend`): a desk's
  ping delivers the clear itself, so it withdraws at once; a phone's ping has no
  voice of its own (its notices reach `notify::Quiet`), so it **leaves the read
  in the told-set** for the next doorbell — the phone's one road to the shade
  (`wake::once`'s `withdraw`, whose notices ride `wake::records` back to
  Kotlin). Forgetting the read where the clear reaches nobody left a bubble no
  later look could take down; that was the phone log's stale bubble (2026-10-09).
  Because a sleeping phone never looks, the node rings the member's other devices
  when the read lands (`common::push::settle`). A phone can also read the room
  from the bubble itself: a room's bubble carries two actions — **`Reply`**
  first, **`Mark as read`** behind it (`Notices.kt`) — and the read's
  broadcast (`Bubbles.kt`) cancels *this device's* bubble at once and hands the
  record's own `id` and `node` to `wake::mark_seen` —
  Rust derives the room (`notify::chat_room_of_bubble`) and POSTs `/seen`, the
  same write the UI makes (`web/apps/tavla/lib/read.js`). Nothing about it is
  the phone's beyond the tap;
- **in front means quiet** — visible + focused marks the stamp and says nothing;
  signed out says nothing, and a failed fetch says nothing ever: no
  "couldn't check" bubble.

### The phone — wake, fetch, speak, sleep

The app registers a UnifiedPush endpoint when a distributor app is present (the
family's own ntfy, or any UP distributor — the de-googled path, an FCM-bridged
distributor being the member's choice and never ours). The UP receiver (small
Kotlin, the one platform piece) starts the core briefly: connect → `Online` →
views re-requested → diff → a local notification through the OS channel → sleep.
No foreground service, no socket held: the *node* holds the state and the wake is
a doorbell. No distributor → no wake → everything catches up on open.

Off the desktop a ping walks the mirror and says nothing
(`notify::SPEAKS_FOR_ITSELF`): the share that rings the doorbell pings the socket
in the same breath, and an app that ran the projection on the way past would mark
the told-set and leave the wake with nothing to say.

### Reply — the member's own words, out through the same door

A room's bubble carries a second action, **`Reply`**, for the owner's reason: a
phone that notices a message should answer it without being opened. It is the
exact inverse of `Mark as read` in shape and the same in kind — the member's own
write, composed and owned by the core.

- **`node` gates both actions.** They are added only where the record's `node` is
  non-empty — a room's own bubble, never the group's header, never a clear — so a
  bubble that drew no line offers neither. **Reply is first**, so it is the
  shade's primary; the read action stands behind it.
- **Kotlin carries the text and nothing else.** `Notices.reply` puts a
  `RemoteInput` on the action — its **`FLAG_MUTABLE` is load-bearing**, because
  Android 12+ attaches typed results to a mutable `PendingIntent` alone — and the
  intent carries only the record's own `id`. `Bubbles.kt` reads the words off
  `RemoteInput.getResultsFromIntent` and hands them to `wake::reply` on a
  background lane under `goAsync` + a wake lock, exactly as a read does. No room
  id and no sentence is built there: the room is derived in the core
  (`notify::chat_room_of_bubble`).
- **The text rides the plain message door.** Rust composes every word
  (`http::reply_request`): `POST /tavla/conversations/{id}/messages` with
  `{"text", "client_id"}` — `slepau/tavla/src/ends.rs::post_message`, the same
  call the UI's send makes (`web/apps/tavla/store/views.js`). **A reply is a plain
  message**, never the OpenAI door: 
  a mention typed into a bubble starts no turn (the box's own chain rule is what
  answers a room, `docs/tavla.md` §4), and there are no attachments. The
  `client_id` is minted in Rust (`client::proto::mint_op`), never the webview's
  vocabulary, and is what the box dedupes the retry on.
- **Offline is a durable per-device outbox**, mirroring the delete queue exactly
  (`Shell::queue_reply`, `paths::outbox_path`, `http::drain_outbox`, spawned on
  `Online`): the entry is queued *first* and then posted, and a transport failure
  or a 408/409/5xx leaves it for the next `Online`. It is a pending write like any
  other — it counts, names `conversations/<room>/messages`, and "Syncing" covers
  its drain. This is the device's own act and **local-only**: no server-side state
  about devices or their shades is added, and a wake — which is a wire — flushes
  it (`wake::once` → `http::flush_outbox`).
- **The answer forks in one pure place** (`http::reply_verdict`), the same
  three-way fork a webview's queue makes
  (`web/apps/tavla/lib/sync.js::later`/`refused`): 2xx landed, 408/409/5xx **and
  401/429/3xx** retry, the rest of the 4xx final. **Only a landed write deletes
  the words**: a Retry keeps the entry and says nothing (a durable queue is not a
  failure), and a final refusal keeps it too — a write that did not land never
  loses the member's words — and is answered with the box's own reason
  (`wake::reply` → `Bubbles.kt`'s `Notices.failed`). A 401 is a session past its
  cap or revoked and a 429 a rate limiter, so both wait rather than throw the
  words away; this client follows no redirect
  (`redirect(Policy::none())`), so a 3xx is the box not answering at all.
- **A hard failure is not a silent swallow.** `wake::reply` refuses before it
  dials when there is nothing to say (a blank reply is not a message), when the id
  names no room, or when there is no family to queue under — and a box that
  answers a final no is answered with its own reason, the same witness — and
  `Bubbles.kt` turns a non-empty reason into a bubble of this device's own
  (`Notices.failed`, one stable id). *Failures say nothing* is about other
  people's facts, never the member's own act: words typed into the shade and lost
  with no witness is the one silence the phone will not keep.
- **A reply brings the bubble down.** Replying is reading (the owner,
  2026-10-09): the room's spell ends locally on every path (`wake::reply`'s
  `Notify::forget`), a reply that landed is followed by the box's own `/seen`
  so the member's other devices withdraw too, and `Bubbles.kt` cancels this
  device's bubble whatever the wire says.

### The voice

`first_boot.rs` is the reference; a notification is its tersest form. Title one
sentence with a full stop; body one more or nothing; no ids, no counts of bytes.

| Kind | One | Many |
|---|---|---|
| Shared | `Anna shared a note with you.` | `3 notes shared with you.` |
| Conflict | `Groceries came back as a copy.` — body `Yours and Anna's, side by side.` | `2 notes came back as copies.` |
| Chat | `Lyra finished in Groceries.` — `Anna wrote in the kitchen.` — `milo said something.` (a pair — the row is the person — and any room with no name); body is the newest line | the room's own tail, and the group header `Groceries has new messages.` — body `3 chats have new messages.` |
| Join | `A new box wants to join.` — body `tuvok is waiting for your yes.` | |
| Safety | the worry line `safety.rs` already writes | |
| Update | `Talebox 0.7.9 is out.` — body `You're on 0.7.8.` | |

### The record — the one contract between the two ends

The core composes every word (`notify::compose`) and prints the record
(`notify::Notice::record`); the phone's poster (`Notices.kt`) renders it and
decides nothing. The desktop's `Native` deliverer reads the same record and
uses only its sentence — the richness below is the phone's.

```json
{
  "event": "notice", "kind": "chats",
  "id": "talebox-chat-babab_dabab",
  "title": "anna wrote in Groceries.", "body": "did you get the milk?",
  "path": "/app/tavla?c=babab_dabab",
  "alert": true, "clear": false,
  "group": "talebox:chats",
  "node": "babab_dabab",
  "room": "Groceries", "who": "anna", "face": null, "summary": false,
  "me": "momo", "me_face": null,
  "me_mark": {"kind": "disc", "mark": 2, "tint": "#c26a3a"},
  "tail": [
    {"who": "anna", "text": "did you get the milk?", "at": 1700000000,
     "image": null, "face": null, "mark": {"kind": "disc", "mark": 1, "tint": "#4ac06c"}},
    {"who": "Lyra", "text": "got it", "at": 1700000060,
     "image": null, "face": null, "mark": {"kind": "lyre"}}
  ]
}
```

- **`group` is one key per kind** (`notify::Kind::group`). The rooms share
  `talebox:chats` and a group **summary** (`summary: true`, its own stable id
  `talebox-chats-summary`) names the room whose `updated` is newest, with the
  count alongside when there is more than one — and is **silent**, because the
  buzz belongs to the room's own bubble. Every
  other kind (`talebox:shared`, `talebox:conflict`, `talebox:update`) has its
  own key, so an **update bubble is standalone and cannot be swallowed by a
  chat burst** — the owner's ask. The summary comes down when the last room is
  read (`Notify::withdraw`), because a header with nothing behind it is a
  bubble about nothing.
- **`node` is the newest node the tail drew** — the room's own `last.node`
  (`conversation::view::Last`), and present on a room's bubble alone: `null`
  for every other kind, for the chat summary, and for a withdrawal, because a
  bubble coming down carries nothing new. A read marks **a node, not a time**
  (`conversation::spine::mark_seen`, `slepau/tavla/src/ends.rs::post_seen`), so
  this is what a **`Mark as read`** action posts back: the record's own opaque
  `id` plus this key, and the core derives the room from the id
  (`notify::chat_room_of_bubble`) exactly as it composes every sentence. The
  phone composes and parses nothing — a room id invented there would be the
  second vocabulary that drifts the first week.
- **`room` and `tail` make the room a conversation.** `room` is the room's own
  name — the box's **viewer-aware** row title (`conversation::view::row_title`,
  so a pair is the other person, §6), never one it does not wear; `tail` is the
  last few messages,
  oldest first, each with its speaker, its words and its stamp — `MessagingStyle`
  on the phone. `who` is the last speaker, the bubble's own person. Every word
  in the tail is the view's **own one line**: a message's `preview`
  (`ViewMessage::preview`, `conversation::view::readable_markdown`'s words,
  markers gone) is what a line says, not the raw `content` the web renders as
  markdown — Android's shade takes a plain `CharSequence` and can render none —
  and a line that carried a file but said nothing shows the file's name, which
  the box's `preview` already is (`conversation::view::preview_of`'s rule),
  **until the box says what the file is** (`notify::kind`): then the line says
  what a person would — `sent you a photo`, `sent you 4 photos`, `sent you a
  video`, `sent you an audio`, `sent you a file: report.pdf` — and a line that
  had words of its own keeps them. A room whose tail
  was not fetched still has one line: `chat_item` seeds the tail from the row's
  own `last`, so **a later message in a spell changes what the bubble says**
  even though `alert` is false and nothing buzzes a second time — the owner's
  ask, and the thing a member needs to see the bubble has moved on. The
  composed `body` is that newest line too, so the desktop and the headless lane
  see the same change.
- **`image` is a local path, not a URL.** A line whose picture the app can show
  carries the file the wake fetched into the media blob cache; the poster turns
  it into a content URI. **Only a photo and a video have one**: the picture's
  pre-warmed 500 rung (`?type=image/webp&max=500_2`), and for a video its own
  still one millisecond in (`&ss=1`) — frame zero of real-world video is
  routinely black, which is why the store pre-warms that key
  (`web/common/utils/media.js::VIDEO_POSTER_Q`). An audio or a file has no
  picture to show, and the words above are what the member gets. **No word or
  URL is built in Kotlin**, and the lock screen is where the member's own
  privacy setting, not ours, decides whether a picture shows.
- **`face` is the sender's own picture, when the wake found one.** `Notice::face`
  is the bubble's own speaker's (`Notice::who`) — the **notification's own face**,
  which the phone draws as the shade's large icon (`Notices.kt::say`) — and
  `Bubble::face` is each tail line's sender's, so one expanded bubble can show
  several faces at once. Both are local file
  paths like `image` (`notify::picture`), turned into a content URI by the
  poster, and both are `null` when the wake found no picture. The wake looks a
  speaker up in the family's roster (`GET /auth/fed`, `notify::roster`/
  `notify::faces`): a speaker with no photo, or a roster that answers nothing,
  leaves `null`, and the phone draws its own bundled neutral default
  (`res/drawable/ic_face.xml`) — **never Android's letter chip, and never a
  second app glyph beside the face**. The group summary and every non-chat row
  carry none.
- **`mark` is what a speaker's face is where there is no picture**
  (`notify::marks::worn`, the shell's mirror of `identity.js`): `{"kind":
  "disc", "mark": 0…3, "tint": "#rrggbb"}` for a person — one of four glyphs
  cut from the name's own hue — and `{"kind": "lyre"}` for **the box's own
  words**, whose face is her lyre (`web/apps/tavla/LyraMark.svelte`) and not a
  plate at all (the owner's ruling, 2026-09-28). **No fifth glyph id is
  invented**: the four are people's. A picture always outranks a mark, and a
  line that names nobody carries neither — the bundled disc again.
- **`me` is the member's own name**, off the claims this device cached for
  `/auth/user` (`notify::member`): the `MessagingStyle`'s **user person**, the
  phone's owner. `me_face` is their own picture where those claims name one,
  and `me_mark` the disc their name derives where they have none. It is **never
  `who`**: Android reads the user person as the phone's owner, so a shade-typed
  reply (§Reply) is shown as that person's — naming the sender there put the
  member's own words under somebody else's name and face. `null` on every row
  that is not a room's, and on a device whose session the box never named; the
  phone then keeps the app's own name.

### The wake's extra fetch — bounded twice

A richer bubble costs a wake **bytes and battery**, so the look that finds a
room rising also fetches its tail (`notify::tails`), in one place, and only for
the rooms that are actually rising. It is bounded twice:

- at most **TAIL_ROOMS = 3** rising rooms per wake (about what a shade shows
  at once; a storm of rooms turning unread must not become a storm of requests
  on a phone that was just woken) — the rest keep their sentence and no tail;
- at most **TAIL_MESSAGES = 5** messages each (`conversations/<id>` with
  `{"limit": 5}`, the tail read `slepau/tavla/src/socket.rs` already serves) — a
  collapsed bubble shows one line and an expanded one a glance, not a scrollback.

Nothing bubbles → no request; the app is in front → no request (the look is
hushed, and nobody reads it). A failed read leaves the bubble its sentence and
nothing more: failures say nothing, ever. One picture is fetched per room — the
newest the tail carries — because that is the picture a collapsed bubble and a
lock screen show. **What the files are** is the box's to say, never the name's
extension (`notify::kind`): one `HEAD` on the record's own bytes
(`/kurji/kurji/<id>?raw=true`, the door `web/apps/tavla/lib/kinds.js` knocks on)
per id, kept for the process by `notify::KINDS` — a record never changes type
under its id — so a record is never asked about twice in one run, and a refusal
is kept too. A record nobody answered for leaves the file's own name and no
picture, which is exactly what the bubble said before.
**The family's faces** (`GET /auth/fed`, `notify::roster`)
ride the same wake: one request, only where a room is rising, and **one picture
per distinct person the lines show** (`notify::speakers`) — however many lines
they said, or of the wake's rooms they said in — so rubend's words wear rubend's
picture and a sender the roster doesn't name (milo) keeps the bundled default;
a roster that doesn't answer is no roster, and every face falls back to the
bundled default. That decoration says what it did: one `info` per wake naming
what the roster gave and how many lines drew a face.

### Channels — deferred, and why

The owner deferred a channel per kind "unless it's on our path and easy". It is
not free: each channel needs its own name and description resources, and the one
channel is a deliberate promise — **a person turning Talebox down has one switch
to find, not five**. The grouping is what compresses a kind, so the channel
stays one.

## What this refuses

- **A notice store, anywhere** — not in the log, not beside it: stored notices
  are frozen derivations, and the log gains zero keys (`node_wake` aside).
- **Content in a push** — impossible rather than forbidden: the sender has no
  body parameter. The test pins the request shape.
- **A notifications door on vreji** — the feed *is* the existing views; a
  `/vreji/notices` would be the mailbox wearing a hat.
- **FCM/APNs as the default lane** — UnifiedPush first, the family's own
  distributor recommended; vendor lanes only where the platform leaves no floor.
- **A foreground service for this** — wake-fetch-sleep needs none; a *live* phone
  wire would be its own design with its own battery bill.
- **Browser push** — the browser is the guest door; a connected tab already hears
  pings. The *open tab's* half — title count, favicon dot, a Web Notification
  where the browser allows one and the tab is hidden — landed with the chat row
  (`docs/tavla.md` §6, `web/apps/tavla/lib/{notices,tab}.js`), and its ask is
  now deliberate and once (`web/common/stores/alerts.js`, the account page's
  switch): the tab reads the browser's real permission, a denial is said, and
  **only a desktop browser is a target** — a phone browser needs TLS and a
  service worker, so on a phone the voice is the app's.

## Testing — cost-ordered

| Layer | What | Where |
|---|---|---|
| Unit (seconds) | pusher: audience resolution from a fixture `push.json`, `@supers`/`@admins` filtering, the trailing collapse (a burst is one wake; a second write is not swallowed), the author dropping out of the audience, **a read settling a wake still waiting for its room** and **the window outlasting the client's mark delay**, **tavla's `view::due` leaving a caught-up member out of the wake while the socket ping still reaches them**, **the POST has no body** (a recording endpoint asserts `content-length: 0`); auth: enrollment round-trips `push`, `push.json` written, capped with devices; client: told-set once-per-thing, rise-only, coalescing, in-front suppression, the walk's diff, the shell paths pinned to `island_prefix`, and the chat row's **watermark** (a stamp not announced is news, a read forgets it and withdraws the room's bubble), its **record** (group, room, who, the tail's bounds, the silent update's newest line), and **a withdrawal on the device's own look** however the rise is hushed; the app: **a reply composed here** (the room's message door and the two-field body), **its answer's three-way fork** (2xx landed / 408–409–5xx retry / the rest final), **the outbox round-tripping, deduped by `client_id` and gone with its file**, and **a reply refused with a reason and no dial** for an empty text or an id that names no room | each crate |
| `tests/it` (seconds per suite) | a booking wakes a local endpoint listener as `@supers` and an approve clears the joins view; a safety transition wakes once, holding red wakes zero more | `slepau/talebox/tests/it/` |
| Headless lane (`test app`, minutes) | Anna shares → John's `app_headless` prints one `notice` and a re-edit prints none; a stale-base write → `conflict` notice; resolving zeroes `views/conflicts` with no further notice | `web/e2e/shell.test.js` |
| Device checklist (nothing provable at a desk) | UP registration against a real ntfy; a wake with the app killed; the OS channel's bubble; a click landing on the inbox; **a `MessagingStyle` expansion, the group compression and an update standing apart; a silent update's new line; a picture on the lock screen through the FileProvider URI**; **a `Mark as read` tap taking this device's bubble down and the room's dot clearing everywhere, with the app killed**; **a `Reply` typed into a bubble landing in the room as the member** (in the shade, `FLAG_MUTABLE` intact, the bubble gone — a reply is a read), with the app killed; **a reply typed with no signal landing on the next `Online`**; and a reply that could not even be queued showing its follow-up bubble**; battery over a week of family-normal traffic | `app/TO_FIX.md` list |

## Honest residue

- **First sync suppresses** — everything is "new" then; the baseline walk marks
  told without speaking, and a told-set is device-local by design, so an
  informational row may be said once per device. For "few and chosen" events that
  is acceptable. The chat row's memory is device-local in the same way: a room
  *this device* has announced at a stamp is not announced again at that stamp,
  whichever member is signed in on it — one device, one attention. A device that
  has never met a room does bubble it, first look or not: the fifty-chat storm the
  old seed avoided was the price of a lie (a room could be silent because another
  device knew it), and the owner ruled the bubble is wanted.
- **A read can cost a wake the device did not need.** `push::settle` rings an
  endpoint with no pending wake for the room, because the node cannot know whether
  a bubble is standing on it — that would be box state, which this feature
  refuses. A device woken to find nothing to take down says nothing and sleeps
  again, and the trailing window bounds the cost to one ring per burst.
- **The desktop cannot take its own bubble down by id.** `notify-rust` closes
  through the handle a click is already waiting on, so `Native` forgets the
  standing id and lets the next bubble replace it. It costs nothing in the
  ordinary case — a desktop bubble only stands while the window is behind
  something else, and reading is in front, where the bubble was hushed — and the
  phone, where withdrawal matters, is the OS channel's.
- **A wake is best-effort and the timing is the endpoint host's.** A dead
  distributor or a dropped POST means the device learns on its next open, today's
  floor; the host sees one POST per settled burst — the window *delays* it,
  never drops it — and a self-hosted distributor keeps even that at home. The
  payload is empty either way.
- **A cold phone wake hears chat rooms, at the cost of one more dial.** Tavla's
  sidebar rides a *carried* connection (`core::TAVLA_STREAM`), so a wake that
  brought up the primary alone had nowhere to read it from;
  `Shell::start_alone` now carries tavla's wire too (`core::ALONE_STREAMS`) and
  waits for its `Online` inside the wake's own patience. That is one extra
  connection for the length of a wake, dropped with the rest — still no socket
  held. A wire that never answered leaves the chat row for the next open, as
  before. Every durable tavla save pings `conversations` to **every member's
  socket** — the writer's own device included, so the view that settles its
  ghost is fetched — and the wake is the smaller audience
  **but the write's author, and but a member whose own seen already covers the
  newest word** (`conversation::manager::save_conversation` →
  `common::push::subscribe`; `common/src/push.rs::news` drops the author and the
  caught-up, so a person's own device is never rung by their own hand), so the
  sentence a message earns is one the doorbell can now actually say — and the
  answer's wake is not spent on the write before it. **A turn still answering
  arms none at all** (`save_conversation_quiet`, `proxy::TurnState::save_step`):
  each intermediate step — a tool call, a step's thinking — is saved and pinged
  to the sockets, and the wake waits for the answer's own end, so the phone is
  rung once, when it stands, never at each landing. A **read** is its own ring now: the
  member's other devices are woken to withdraw, unless a wake for that room is
  still waiting out its window, in which case it is cancelled instead
  (`push::settle`).
- **A federated household can poke one endpoint twice.** A `Ping` carries `users`,
  so a peer's ping wakes local registrations — what makes a write at north reach a
  phone at south. It carries `wake` too, so a turn in flight at the near box lands
  quiet on the far one: the flag crosses as `Some(false)` only when the wake is
  suppressed, and its absence — `None`, which every ordinary ping still sends byte
  for byte — is "may wake" (`common/src/wire/tests.rs::
  a_suppressed_wake_crosses_and_an_ordinary_ping_pays_no_bytes`). What does **not**
  cross is the author and the caught-up set: a peer box resolves its own wake
  audience, so its pusher rings everyone the ping names, the writer's own hand
  included. But an op-log replay puts the same device record on every box, so
  one shared write can ring one phone from two boxes: two POSTs, no bodies, each
  box's own window. De-duplicating would need cross-box wake state, which costs
  more than it saves.
- **`push.json` is a capability file** — treated like `devices.json`: `keys/`,
  owner-only, never committed, rotated by re-enrollment. It rides the spine and
  the pool too: `Op::DeviceEnroll` carries the whole user record, so a registration
  lands in redb and in sealed heads, as the argon2 password hash does — worth a
  deliberate decision if that discipline is ever meant to reach that far. A
  screen may show *that* a device is registered — the keeper's family page reads
  `GET /auth/fed/wake` for who, role, device name and the two seconds — but
  never the endpoint: that row has no address field at all, and the capability
  URL stays in this file.
- **The Android device pass is owed, and iOS is named with it — not built.**
  Everything above the JNI door is asserted here; the on-device proof needs a
  phone, and the build loop has no NDK. iOS is the store lane's vendor either way.
- **The picture is the one thing a desk cannot finish.** The wake fetches the
  newest picture's bytes into the media blob cache and hands the record a path
  (`notify::picture`); the phone turns it into a content URI through the
  FileProvider the manifest already declares (`file_paths.xml` grants the data
  dir). Whether SystemUI can read *that* URI on a real phone — and whether the
  member's lock-screen privacy setting hides it, which is theirs to decide — is
  a device row (`app/TO_FIX.md`), not a cell. A picture that never arrived is a
  line with no image, never a broken one.
- **The desktop reads the same record and shows the sentence.** `Native` has no
  `MessagingStyle` and no groups, so the tail, room and group fields are the
  phone's; the one contract is still one record, and the desktop's bubble
  replaced-in-place behaviour is unchanged.
- **A wake's tail can be behind a save it has not heard about.** The tail is
  read from `conversations/<id>` on the carried tavla wire, the same view a
  device refetches on every ping; the ping is what settles it, and a wake that
  read before the save says the room's sentence with one message fewer rather
  than a lie.
