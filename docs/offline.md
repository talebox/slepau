# Offline — the device is a replica

How the Talebox app behaves with no network, and the design that makes it one
story instead of a pile of special cases.

> **Status: built** — the honesty state landed 2026-09-07 and the replica
> became per-family at F5 (2026-09-11); swept 2026-09-26 at `c79826f0` —
> held by `client/src/family/store.rs` (the app half is
> `docs/family_client.md` F5/F6).
>
> The **web layer** now holds the same rule: the core's own "there is no box"
> `503` has one marker (`web/common/utils/network.ts`'s `is_offline`), every
> page that reads a box answers it with one sentence and stops
> (`web/common/comps/Offline.svelte`), and a tavla message typed with no box
> survives a reload in the device's own blob (`tavla:cache`'s `owed`).

## The stance — decided

**Never lose a write, never lie about a read.** Writes enter the journal first,
always; reads the cache can't answer fail honestly. One step further: **the device
is a replica** — notes live here first and go home when they can, which is what the
app's own greeting says. F5 made the replica **per family**: each key holds its own
journal, mirror, delete queue, media LRU and told-set under `families/<hex root>/`,
and "the box" below is whichever box of that family answered.

| verb | offline behaviour | mechanism |
|---|---|---|
| edit a note | works | journal (unchanged) |
| create a note | works | journaled field patch under a client-minted id |
| read any note | works | the mirror (below) |
| list views | work, incl. offline creates | mirror + overlay |
| delete a note | works | queued deletes (below) |
| search | works over what's here | local fallback over the mirror |
| upload a photo | works | spool (unchanged) |
| view a photo | works if seen before | media blob cache (below) |
| kurji lists/stats | last-known | kurji's own cache namespace |
| send a chat message | works, queued here | the device's outbox, written to `tavla:cache` (`lib/sync.js`) |
| read a page only a box answers | fails honestly, in one sentence | the core's offline `503` → `is_offline` → `Offline — N saved here` |

## The mirror

On every `Online`, the core walks `views/notes`, refreshes every note whose
`modified` moved (`chunks/<id>` and `chunks/<id>/value`), drops the ids the box no
longer lists, and keeps an id index (`/talebox/ids`) so the next cold start knows
what it holds — dacru's `Syncer::resync`, ported. The mirror has no cap: notes are
text, and a household's worth is megabytes. Rules the walk keeps:

- **A pending write is never clobbered.** A whole value the journal still covers
  keeps the member's bytes; the box's version lands after the drain, through the
  ordinary ack → refresh path.
- **A queued patch is what the editor reopens on.** The walk asks the box for
  `chunks/<id>`; a queued edit lives at `chunks/<id>/patch`, which the walk never
  touches, so one note is answered by two reads. A read of `chunks/<id>` lays the
  queued patch's fields — title, body, parents and access — over the cached view's, and
  **the base stays the node's**: `value_hash` names the version of record, and the
  patch has not landed. Folded, the editor opens on what was typed, and a save from
  it is the patch's own fields against the same base — it coalesces onto the
  resource and loses nothing (`client/src/journal.rs`, `Log::push_at`). Both field
  clients fold where they answer a cached read: the app's core (`Shell::cached`) and
  the web (`view_with_patch`, `web/apps/chunk/store.js`). **A save whose patch is
  still queued asks no box for a version** — the base is still the version of
  record, and `Log::push_at` keeps the oldest base while the newest value wins, so
  N edits in one session are N fields on one patch
  (`web/apps/chunk/pages/fields.js`'s `still_queued`). Asking anyway is how a save
  went nowhere: offline the read has no answer, and the words never left the
  editor. Creates have no such gap.
- **A pending create is never "dead".** An id the box's list doesn't know is only
  removed if the journal isn't carrying it.
- **A card is the words this device typed.** A list view (`views/well/<id>`,
  `views/notes`) is the box's rows, and the socket is what repaints them — which
  is no repaint at all with no box, so a card kept showing the pre-edit text long
  after the person had typed new words (the owner, offline on the phone: *"it
  didn't even update on the cards back in Well"*). The note's own read is the
  patch fold above; a **list** is folded by the field editor's own echo: the save
  records the fields it made (`web/apps/chunk/owed.js`), every list view the page
  hands out is folded over them, and a version the box names that holds those
  words retires the echo — the row is the box's again. That echo is the session
  it was typed in; **the cold start is the journal's**, so the core folds the
  queued patch over every row a cached view still carries — a list's rows and a
  well's children alike (`Shell::cached` → `with_queued_row`) — before any
  editor has reopened. Only words move: the `value_hash`, the counts, the unread
  mark and the owner stay the box's.

## Creates — client-minted, journaled

In the app a create is what an edit always was: a **field patch** —
`{title, body, parents}`, or `{title, body, parents, access}` on a save that
moves the shares — under an id the client mints (32-bit proquint, same as
`client::proto::mint_op`), sent to `chunks/<id>/patch` with no `base`, which is
exactly how the box knows a birth (`dbchunk::Patch::apply`; `docs/notes.md`,
"Writes are field-shaped"). The note is assembled where the bytes are, never here,
and a taken id is re-minted by the core, conflict-free. Both doors speak it: the
browser takes the same write, because the HTTP create is a whole value and the web
does not assemble notes.

The box's `views/notes` can't list a note it hasn't heard of, so two things cover
the gap — the create **opens in the editor immediately**, on the fields it was made
with (the patch is mirrored at queue time, the view replacing those fields when the
box answers), and the core **overlays journal creates onto the cached
`views/notes`**: a row synthesized from the queued patch's fields (`id`,
`modified = now`, the body's ten-line preview), prepended. Well and graph rows carry
props/edges the core would have to fake, so they get no synthesized row.

## Deletes — queued beside the journal, not in it

The journal cannot say "delete": an `Entry` is a signed value, and the signing
domain (`talebox-entry-v1`) is a protocol every stage, replay and federation lane
understands. Tombstones in the journal are the right long-term answer *if* deletes
should ever travel signed through stages — that day, they inherit this queue.

- A `DELETE /chunk/chunks` the box can't hear lands in a **per-family delete queue**
  (`deletes.json`, beside the journal), answered `202 {queued}`; the ids vanish from
  the mirror immediately (cache entries removed, view rows filtered) and the queue
  counts into the honesty state like any other pending write.
- The queue drains when a box is back — whichever the plan dials — and **after**
  the journal is empty, so a queued create can't be deleted before it lands, over
  the same HTTP door the delete would have taken online. A 2xx confirms; a 4xx also
  confirms ("already gone", "not yours"); anything else stays queued.

Known limit, accepted: a delete is unconditional at the box, so a note someone
else edited after your offline delete still dies — the online delete's own
property, with a wider window.

## Search — the box's index, then ours

`POST /chunk/search` unreachable falls back to a case-insensitive substring walk
over the **fields** here — every mirrored row's `props.title` and its `body`, plus
the queued creates' patches. The whole values the mirror also holds (base chains,
and the raw editor's) are deliberately not walked: a note's text is not a thing
this side reads (`docs/notes.md`). Answers come in the shape the search page eats
(`id`, ten-line preview, `modified` when the view is mirrored), marked
`x-talebox-cached: 1`; the box's real index and its ranking win whenever it can be
asked.

## kurji

### Media

`GET /kurji/kurji/<id>…` and `GET /kurji/blob/<hash>` are content-addressed and
immutable per `(id, version)` — kurji dedups by blake3 — so viewed media goes into
a capped disk LRU (256 MiB, entries ≤ 32 MiB, evicted oldest-first) and offline
the same GET answers from it, **windows and all**: a `Range` is cut from the held
file (`206`, `content-range`, `accept-ranges: bytes`), so a track played from the
cache scrubs rather than merely plays.

What is held is only ever a *whole* answer: a `200` whose every byte passed
through the shell, which is why a window is never the start of an entry and a
half-downloaded file never becomes one. A file past 32 MiB is not kept either —
one of those would evict half the cache for a single listen. So what a camping
trip does **not** have is a track that was stopped a minute in (its body was cut
short, so nothing was kept) and an original over 32 MiB; both want a deliberate
download, which the app does not have yet.

Element loads (`<img>`, `<audio>`, `<video>`, `<object>`) reach all of this
through a **loopback HTTP origin**, not the `tauri://` door
(`app/src-tauri/src/media_origin.rs`): the door answers in one piece and hands
the body over with no `content-length` on it, which is a media element that
cannot seek. Range requests still travel to the node — and to the cache's own
slicing — only now with the length on the answer. Uploads spool, unchanged.

### Views

Kurji's stream was deliberately uncached because resource names collide across
services (`user`, `views/…` exist on both chunk and kurji) in one map. It now has
its **own cache namespace** (`kurji_cache.json` per family), answering last-known
offline like chunk's do.

## HTTP reads — the hole the socket split left

Everything above is a *socket* read or a *write*: the core answers those from the
mirror, the kurji cache namespace, the journal or the spool, so the page never
hears an outage. A **page request** is neither. It goes out through the core's
`http_fetch` (`app/src-tauri/src/http.rs`), which caches exactly three HTTP
answers — whoami, a media GET's bytes, and the local search fallback — and
anything else with no box to ask comes back as the core's own **`503 Offline`**
(`app/src/bridge.js`): status `503`, statusText `Offline`, body
`Couldn't reach your family's boxes: …`. It is not a service refusing — it is
nobody to refuse — and before this split the web threw the status away and
rendered the body as a red card, or spun forever waiting for a request that had
already come back.

One marker now names it, and only it (`web/common/utils/network.ts`):
`is_offline(e)` is true for a rejection whose answer was `503` **and**
statusText `Offline` **and** the core's body; a real service's `503 Service
Unavailable` — even one echoing the core's words — is an ordinary refusal. Every
page that can meet it has one branch and says the same sentence
(`web/common/utils/offline.js`, `web/common/comps/Offline.svelte`):

> `Offline — N saved here` (the journal's own count), or `Offline — the box isn't there.`

and stops. No raw status code reaches a person, no toast repeats once per poll,
and no spinner is the last word. Home answers silence instead of a line: its
strips are capability-gated, and offline is already the machine's hue — what it
must not do is invent a household out of a read that never happened.

## The honesty state is the machine's

"Offline" is a standing state, not news — so it lives on the machine's hue channel
(`safety`: the serration, the berthed pip, home's ring), not in a pill painted over
the island, and so do a lost connection and a session the home refused. The old
corner pill is gone, and so is the launcher's line of words: the tinted frame says
*that*, and the one state that needs a person — signed out — gets the one act,
`Signed out — log in again` (in the app: `Signed out — tap to sync`) bottom-left
where the cards live.

Ratified, so it stops being re-asked: a gear is **always on screen**, whatever its
size, and the machine is the **only** status surface — in the plain browser too,
where the socket is the truth `honesty_status` does not mute
(`web/common/utils/honesty.ts`, fed by `Shell.svelte`; a socket refused before it
opens asks `/auth/user` once and a 401 ends the reconnect loop). Words are the
exception: the bottom-left card (`Notifications.svelte`) for in-app sentences, OS
app notifications for the rare things that strictly need words. Canonical wording:
`docs/ui/chrome.md` §"The gear is the status".

## What still needs a box

- **Any page that reads the box itself** — auth's front desk, People, invites,
  settings, the family page; kurji's library and a view's listing; vreji's log
  and its stats. The core caches no HTTP page, so these say the one offline
  sentence and stop; they do not invent rows, and they do not offer a retry
  that can only fail.

### A poll that found no box backs off

A page that reads the box is not a person asking — a poll is a courtesy, and
being told "there is no box" is not a reason to ask again at the online
cadence. The clock is one module (`web/common/utils/backoff.js`), read by kurji's
room and by a chat's picture kinds alike: after
each consecutive "nothing answered" the wait grows **2 s → 5 s → 15 s → 30 s**,
and the fourth wait is every one after it, so the box coming back at a minute
is still noticed without four requests and one `snapshot "503 …"` a round in
logcat. Only *automatic* asks ride that clock: a person's own retry (Try again)
never waits, and the first thing that answers — a landed pull, a view read, a
resumed page, the shell's wire leaving `offline`, a socket opening — puts the
fast cadence back at once, with the room's owed read asked then rather than at
the end of the wait. A *person-initiated* read may still answer in words; a
background poll that is refused because the box isn't there says nothing.
- Media bytes never seen from this device — and any file past the cache's 32 MiB
  per-entry ceiling, or one that was only ever heard from its first minute
  (`## kurji`, "Media").
- Share/access changes, settings (`auth` PATCHes) — honest failures.
- Conflict resolution keeps its own rules (the losing op folds into a named copy on
  every replica, never a machine merge — `docs/replication.md`).
