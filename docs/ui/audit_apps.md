# The non-kurji surfaces — seven apps, audited (2026-09-21)

> **Status: audit, 2026-09-21, at `87cf49bb`** — read-only: three parallel
> sweeps (tavla; chunk; play+emojis+samn+zarci) plus vreji and the seams
> read here. No build, no install, no browser, no dev stack touched. Line
> numbers are from this commit — grep the quoted code, not the number.
> Scope: every surface under `web/apps/` except kurji (its own audit), the
> talebox shell, and login/auth (the shell audit's). `docs/ui/atlas.md` is
> generated and untouched.
>
<<<<<<< HEAD
> **Since the audit (2026-09-21).** S1–S3 and V1 landed, in the two apps
> they sit in: samn's dot ages from a released clock (`web/apps/samn/ageing.js`
> — a `node --test` rule), its first boot and its two writes each say what
> the page knows (`web/apps/samn/All.svelte`, `store.js`), and vreji's loop
> is released by `Room`'s `onDestroy` (`web/apps/vreji/loop.js`), so the 9
> requests / 30 s the audit measured after a visit are 0 once the room is
> left. samn's door also stopped refusing pinch-zoom
> (`web/apps/samn/index.html`). P1/P2, E1/E2 and T2 landed too: play's
> `Copy CSS` is now the shipped shape — `web/apps/play/hue.js` holds the one
> recipe table, and `hue.test.js` reads `water.css` itself and holds the copy
> against it token for token, in both themes — and the inert `+` tab is gone
> (`Strips.svelte`). The emoji picker clears below three characters
> (`web/common/comps/emoji_search.js`, tested bare) and `/emojis` copies on
> click instead of no-op'ing (`web/apps/emojis/Index.svelte`), whose door
> also stopped refusing pinch-zoom (`index.html`). Tavla's empty states now
> wait for an answer — "Looking…", or "Can't reach the box just now." while
> `socket_status$` says so — before anything is called empty (`App.svelte`,
> `store.js`'s `conversations_arrived`). **T1 stands**: the ✕ still waits on
> the owner's sentence about what a delete means (`docs/tavla.md:422-428`).
> The reading below is still the reading at
> `87cf49bb`: Z5 on samn's door, and every other row here, is owed.

## 1. The five-line answer

Ranked by how broken, the non-kurji surfaces are: **chunk** is the worst,
because its default note editor throws on open — `comps/FieldEditor.svelte:47`
passes `init:` where the store API takes `init_with`, so the store is born
`undefined` and the next reactive line spreads it, and tapping a note cannot
open one;
**tavla** is second, because one hover-tap on a message deletes anyone's
words for the whole room with no confirm, no undo and no authorship check
(`web/apps/tavla/UserMessage.svelte:106-113`, `slepau/tavla/src/ends.rs:251-256`),
and its empty states say "Nothing yet" while the box has not answered;
**zarci** is the most fictional surface — `Checkout` has no handler
(`web/apps/zarci/Cart.svelte:45`), the cart starts with one item and does not
persist (`store.js:15`), no gate, and product photos hosted on someone
else's server — but its service is named owed (`docs/family_services.md:180`),
so that is a build-out decision, not a bug; **samn** is three one-liners
away (a dot that can never age, a blank first boot, silent writes); and
**play, emojis and vreji hold**: play and emojis have rough edges, and
vreji — the one sound surface — has a single real defect (it keeps polling
after you leave). chunk's is a typo with an app's worth of blast radius;
tavla's needs one owner's call; everything else is small.

## 2. One section per app

**tavla — the parlor** (conversations; island, hue +45). A 1:1 with the box
that becomes a room of people through the header's faces; the box answers
only when named. It does resumption honestly (the cached view paints before
the socket speaks, `store.js:147-164`) and offline sends wear a state, never
an error (`UserMessage.svelte:71-82`). **Worst defect:** the ✕ on every
message deletes it for everyone — no confirm, and the door checks membership,
never authorship (`UserMessage.svelte:106-113`, `AssistantMessage.svelte:291-297`,
`slepau/tavla/src/ends.rs:251-256`), while `docs/tavla.md:116` says "a person
may take their own message out". **Size:** one-liner for the guard, a short
wave for the semantics the doc leaves open (drop-would-empty is a silent
no-op, `docs/tavla.md:422-428`).

**chunk — the studio** (notes; island, hue −15). Well → editor → conflicts →
trash/history; opens on resumption (the root well, server-sorted), and its
undo window is real and reachable (receipts, `/trash`, `/history/:id`), with
conflicts grouped for a human (`conflicts.js:41-64`). **Worst defect:** the
default editor cannot render — `{ init: [] }` vs `init_with` leaves `$notes$`
undefined and `FieldEditor.svelte:88` throws `TypeError` inside Svelte's
flush, so tapping a note does nothing and the side actions (raw toggle,
history, close) are never reached. **Size:** one-liner to fix, wave-sized
blast radius.

**zarci — the shop** (storefront; standalone door, hue −45). A marketing home,
one hardcoded NRF24, a cart. What it does well: cart badge, gallery previews,
an honest "Cart is empty" heading and a real remove-confirm modal. **Worst
defect:** the money path is fiction — `Checkout` has no handler
(`Cart.svelte:45`), `$10` is hardcoded in three places, the cart is seeded
with one item and not persisted (`store.js:15`), the socket is commented out
(`store.js:4-12`), the door gates nobody (`index.js:1-10`), and the product
images come from `media.talebox.dev` (`Home.svelte:33`). **Size:** wave
(surface honesty now; the events door is the service's owed work).

**samn — the antenna** (radio HQ; standalone door, hue +60, super-only). A
dash of nodes that checked in, per-limb readings and light commands, a
schedule editor; the node card answers real questions (battery, both
temperatures, humidity, a queued-command notice). **Worst defect:** the
aliveness dot can never age — `setInterval(update(), 1000)` passes the call's
return value as the handler (`Node.svelte:37`), so a node that went quiet
holds green; the timer also outlives the component. **Size:** one-liner
(each of three: the dot, the blank first boot `All.svelte:17-23`, the silent
writes `NodeDetails.svelte:31-33`).

**vreji — the observatory** (caretaker's room; island, hue −30, super-only).
One screen, three answer-lines, a canvas and a ledger; one gather, a stated
nine-request budget, repaints that never blank (`store.js:120-166`), a
first-paint threshold that plays once, and panels that earn their frame.
**Worst defect:** the loop is never released — `start()` subscribes the
module heartbeat (`store.js:413-424`) and nothing unsubscribes, so after one
visit every other island keeps asking the log nine questions every 30 s,
contradicting `Index.svelte:14-17` ("costs nothing once the island is gone").
**Size:** one-liner (`stop()` from `Room`'s `onDestroy`).

**play — the sandbox** (`/play`; six rooms, no gate, main hue). Each room
says its job and its contract, and the hue defaults equal the locked palette
(`Hue.svelte:24` vs `water.css:72,77-78`). **Worst defect:** the one artifact it
exists to hand back does not match the shipped shape — `Copy CSS` emits
`.island-<name> { --hue-offset }` and `:root`-only blocks (`Hue.svelte:266,269-279`)
where the app writes the offset inline on `<body>` (`islands.js:50`) and the
palette re-runs on `:root, .hue-scope` (`water.css:55-56,171-172`), while the
comment promises "a diff, not a transcription". **Size:** one-liner.

**emojis — the utility** (`/emojis`; picker page, main hue). The shared
picker chunk also embeds: a 1 MB trie fetched once and cached, autofocus,
multi-word ranking, a pagination hint. **Worst defect:** results go stale —
the list is only reassigned at `filter.length >= 3` (`web/common/comps/Emojis.svelte:19-24`),
so backspacing leaves the old answer on screen, with no hint of the
three-character rule, no "nothing found", and no loading or error for the
trie fetch; on the page a click is a no-op (`Emojis.svelte:49`;
`web/apps/emojis/Index.svelte:10` passes no handler). **Size:** one-liner.

## 3. Ranked defects across the apps

Owner's words first; every row has the evidence, what "fixed" means, and the
smallest version of the fix.

| id | in the owner's words | evidence | fixed means | smallest version |
|---|---|---|---|---|
| **C1** | "Tapping a note does nothing — the editor never opens." | `web/apps/chunk/comps/FieldEditor.svelte:47,88`; API `web/common/stores/socket.ts:743-758` | the note screen renders and is editable | `{ init_with: [] }` (+ the same bug at `pages/Notes.svelte:7`) |
| **T1** | "I deleted a family member's message by accident, with no asking." | `web/apps/tavla/UserMessage.svelte:106-113`; `slepau/tavla/src/ends.rs:251-256`; promise `docs/tavla.md:116` | confirm + authorship guard + the owner's call on emptying | hide the ✕ unless it is my message; reuse the drawer's inline confirm (`App.svelte:561-564`) |
| **T2** | "It says 'Nothing yet' while the box is still answering — or offline." | `web/apps/tavla/App.svelte:531-532,666-681`; `store.js:157-166` | loading/offline reads as loading/offline, empty reads as empty | one branch: a "Looking…" line when `$transcript === null`/conversations unarrived |
| **Z1** | "Checkout does nothing." | `web/apps/zarci/Cart.svelte:45` (no handler; no `.checkout` rule in `web/`) | a click that orders or honestly says what happens | a notice: "orders aren't built yet" (or the events door) |
| **C4** | "New note does nothing when the box is unreachable." | `web/apps/chunk/store.js:309-325`; `web/common/stores/socket.ts:592-624` | the editor opens on the draft at once; failure is said | move `editing_id$.set(id)` before the send (`Edit.svelte:65` already seeds from `draft$`) |
| **Z2** | "My cart already has one NRF24 in it, and a reload empties it." | `web/apps/zarci/store.js:15` (no storage anywhere in the app) | empty start, durable cart | `writable({})` + a `localStorage` mirror |
| **Z5** | "There is no way home and no sign-out on the shop or the antenna." | `web/apps/zarci/Index.svelte:29-40`, `web/apps/samn/Index.svelte:59-63`; promise `docs/ui/chrome.md:449-451` | the standalone doors carry the one way out | one `app_href("talebox","/app")` link plus `@comps/Identity` |
| **S1** | "The green dot says the antenna is alive when it went quiet an hour ago." | `web/apps/samn/Node.svelte:37` | a clock that ticks, cleared on destroy | `setInterval(update, 1000)` + `onDestroy(clearInterval)` |
| **C3** | "I type and nothing says it saved." | `web/apps/chunk/comps/FieldEditor.svelte:176-186` | the chrome's tick sees the save | wrap in `report(...)` as `Edit.svelte:279` does |
| **C5** | "A dropped socket is called 'Not saved' and never retried." | `web/apps/chunk/comps/FieldEditor.svelte:194`; model `pages/autosave.js:8-10,18` | a give-up is transient, then retried | use the same `after_rejection` path |
| **V1** | "After one visit to vreji, everything keeps polling the log forever." | `web/apps/vreji/store.js:413-424`; claim `Index.svelte:14-17` | the loop dies with the island | a `stop()` called from `Room`'s `onDestroy` |
| **T4** | "'with people…' opened a blank panel and a Start button that didn't work." | `web/apps/tavla/Picker.svelte:75-82` | loading is a sentence | one `{:else if people.state === "loading"}` line |
| **S2** | "First boot is a blank page." | `web/apps/samn/All.svelte:17-23`; designed state `docs/family_services.md:540-542` | one line saying no node has checked in yet | the same |
| **S3** | "I rename a node and nothing says queued, saved, or failed." | `web/apps/samn/NodeDetails.svelte:31-33`, `Schedule.svelte:21-27` | a pending state on those writes | a notification on the one `send` |
| **E1** | "Emoji results stay for a query I already deleted." | `web/common/comps/Emojis.svelte:19-24` | below the threshold the list clears | an `else` branch |
| **E2** | "Clicking an emoji on `/emojis` does nothing." | `web/common/comps/Emojis.svelte:49`; page `web/apps/emojis/Index.svelte:10` | a click copies, or says why not | `navigator.clipboard.writeText` + a sentence |
| **P1** | "The CSS the playground hands back doesn't paste into the file it came from." | `web/apps/play/Hue.svelte:266,269-279` vs `web/common/optics/styles/water.css:55-56,171-172`, `web/common/stores/islands.js:50` | the export is the shipped shape | change the two selectors and the `.island-*` fan |
| **P2** | "There is a + that adds nothing." | `web/apps/play/Strips.svelte:1183` (with `cursor:pointer`, `title="New view"`) | it works, or stops looking like a control | drop the pointer/title |
| **C2** | "I can't tell which half of the card edits and which opens — on my phone neither shows." | `web/apps/chunk/pages/Well.module.scss:11-20`; split `Well.svelte:106-121` | the ghost labels the doc promises | one visible pencil as `Graph.svelte:113-120` |
| **C6** | "The notes list the offline doc promises isn't routed." | `web/apps/chunk/pages/Views.svelte:4` (import, no route); promise `docs/offline.md:91-94` | either the list exists or the promise is amended | one `Route` + a drawer entry (`comps/Drawer.svelte:28-40`) |
| **Z3** | "The product photos are someone else's server." | `web/apps/zarci/Home.svelte:33`, `Nrf24.svelte:41,50` | box-served images, real alt, a fallback | `on:error` placeholder + honest alt |
| **T3** | "In a room the bot ignored me — nothing says it answers only when named." | `web/apps/tavla/App.svelte:673-677,713` | the hint sits where the act does | a room-aware composer placeholder |
| **T5** | "My upload failed and the only words were a tooltip I can't hover on a phone." | `web/apps/tavla/FileChips.svelte:33` | a visible sentence, and Send disabled while it is the whole message | a chip line or `role="alert"` |

## 4. The drill-down — the worst two

### chunk: C1, the editor that throws on open

**The path.** Any note opens the same way — the well's card half
(`pages/Well.svelte:111`), the graph (`Graph.svelte:116`), history
(`History.svelte:170`), a conflict (`Conflicts.svelte:233`) or a deep link
(`Index.svelte:61`) sets `$editing_id$`; `Views.svelte:43` has `<Edit />`
mounted; `Edit.svelte:650` gates on `value || view || seed` and `:698` builds
`<FieldEditor>`. FieldEditor then: `:47` calls
`db.subscribeTo(CHUNK.view_notes, { init: [] })`; `socket.ts:743-758`
destructures `init_with`, so the store is created `writable(undefined)`;
`:88` computes `titles_of([...$notes$, ...around, ...hits])` and throws
`TypeError: $notes$ is not iterable`. Because the throw is inside Svelte's
`$$.update()` with no error boundary, the rest of that flush is abandoned —
the fields never paint and `.side-actions` (raw-editor toggle, history,
close) is never reached, so there is no escape hatch either. `raw_editor`
defaults false (`store.js:404,425`), so this is the default editor; the bug
landed 2026-09-16 (`4e9e6387`), after the last lane that would have noticed.

**Edge cases a fix must not break.** (a) `init_with` is the pinned contract
(`web/common/stores/socket.test.js:182`) — fix the caller, not the API.
(b) FieldEditor passes no `request_on`, so the first ask must still happen
(`socket.ts:747-756`). (c) Do not seed Well/Graph with `[]`: their
`{#if nodes}` guard (`Well.svelte:103`) is what stops "No chunks here"
flashing before the answer. (d) ChunkDB folds a queued patch over
`get(held)` (`store.js:36-43`), and `view_with_patch` returns the view
untouched when there is none (`store.js:165`) — note views must keep passing
no init, or the offline fold loses its "nothing to fold" case. (e) The same
`{ init: }` mistake sits at `pages/Notes.svelte:7`; routing that page (C6)
without fixing it would throw the moment it is opened.

**What would pin it.** Nothing today: `pages/fields.test.js` tests
`titles_of`/`candidates` with explicit arguments, and `web/e2e/webview.test.js`
drives `store.js` through the real bridge without mounting a component. A
mounted-component lane is the honest pin — lane 3 (pixels) is still a plan
(`docs/app_testing.md:14`) and no jsdom exists in the tree — so the
cheap stand-in is a pure `node --test` source scan over `subscribeTo(` call
sites in `web/apps/*/**.svelte` that fails on an option key that is not
`init_with`/`request_on`/`request_on_reconnect`. That test would have caught
this and Notes.svelte.

**A fix child touches:** `web/apps/chunk/comps/FieldEditor.svelte:47`
(one line), `web/apps/chunk/pages/Notes.svelte:7` (same), plus the new test
file; if the same wave takes C4/C3/C5, `web/apps/chunk/store.js:309-325` and
`web/apps/chunk/comps/FieldEditor.svelte:176-194` (autosave.js is the model).

### tavla: T1/T2, the delete with no guard, and the empty state that lies

**The path.** The ✕ is drawn on every message, mine or not
(`UserMessage.svelte:106-113`; `AssistantMessage.svelte:291-297`) →
`delete_message(msg)` (`store.js:806-810`, silently returns on no id, no
node, or busy) → `patch_conversation(id, { drop: msg.node })` (`store.js:497-503`)
→ `PATCH /tavla/conversations/{id}` (`slepau/tavla/src/ends.rs`), which
checks membership via `open_conversation` and the "still answering" 409
(`ends.rs:190-207`), then `tree.drop_message(key)` (`ends.rs:251-256`,
`conversation/tree.rs:475`) — a key, no author — saves and pings; the reply
is the new view and it replaces the transcript wholesale (`lib/sync.js:93-115`).
When the drop would empty the view the head is cleared, the view falls back
to the newest leaf, and the dropped message returns: the ✕ does nothing and
says nothing (`docs/tavla.md:422-428`; the ignored cell is
`slepau/talebox/tests/it/tavla_blind.rs:1157-1160`). T2 is the same class of
silence in the other direction: `{#if !$messages.length}` (`App.svelte:666`)
draws "Ask Lyra anything" before any view has arrived, and the drawer's
`{#if !$conversations.length}` (`App.svelte:531`) draws "Nothing yet"
whenever `conversations` is unarrived — `store.js:157-166` is explicit that
`null` means "no view and no seed", so the branch already exists to be read.

**Edge cases a fix must not break.** (a) The 409 while a turn runs
(`ends.rs:202-207`) and the client's `$busy` disable (`UserMessage.svelte:111`):
a confirm must inherit both. (b) Dropping replays the rest onto a branch on
the box (`conversation/view.rs:1095,1137`) — the confirm must add no new
write. (c) A person must still be able to take their own message out, which
`docs/tavla.md:116` promises. (d) A drop on a file- or chart-bearing node
re-derives claims (`docs/tavla.md:290-292`); authorship-only changes leave
that alone.

**What would pin it.** The box half already has the ignored cell —
un-ignoring it is the honest gate, but it needs the owner's call between
"empty the chat" and "refuse, delete the chat instead". The UI half
(authorship, confirm, the last-message case) has no pin: there is no tavla
spec under `web/e2e/` at all. The cheap half is a pure predicate beside
`lib/rooms.js` (`may_drop(msg, me, in_room)`) with `rooms.test.js`'s 91-test
style; the confirm/mount itself only a pixel lane can pin.

**A fix child touches:** `web/apps/tavla/UserMessage.svelte`,
`AssistantMessage.svelte`, `store.js:806-810`, `App.svelte:561-564` (the
drawer's inline confirm) and `App.svelte:531-532,666-681` for T2;
`slepau/tavla/src/ends.rs:245-256` if authorship moves into the door;
`web/apps/tavla/rooms.test.js` + `lib/rooms.js` for the predicate.

## 5. What this did not cover, and the first fix

**Not covered, deliberately:** kurji, the talebox shell, and login/auth
(other audits this round); every Rust backend except the lines a surface
claim stands on; the app's `src-tauri/notify.rs` (the phone half of tavla's
notices); a real 390px browser — every phone judgment here is CSS arithmetic,
and the only honest pin is lane 3, which `docs/app_testing.md:14` still
calls a plan; the running dev stack (nginx :8000, 4001–4009, parcel) — I read
`87cf49bb`, not what is on :8000; and the four apps with no tests at all
(samn, zarci, play, emojis) plus vreji, which tests only `fold.js` — there
the report is code-read and says so.

**First fix: chunk.** C1 is one token (`init:` → `init_with:` at
`FieldEditor.svelte:47`) and it restores the app's entire job — every other
defect on this list either needs a product decision (T1's empty-chat call,
Z1's orders, zarci's events door) or is a polish line. A single fix child can
land C1 with the Notes.svelte twin and the source-scan pin in one commit, and
the same wave can take C4/C3/C5 (offline create, the save tick, the retry
path), which are the parts of promise 12's face a family actually meets.
Tavla's guard is the natural second wave, but it should wait for the owner's
one sentence about what a delete means.
