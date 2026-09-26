# Offline — the device is a replica

How the Talebox app behaves with no network, and the design that makes it
one story instead of a pile of special cases.

> **Status: built** — the honesty state landed 2026-09-07 and the replica
> became per-family at F5 (2026-09-11); swept 2026-09-26 at `c79826f0` — held by
> `client/src/family/store.rs` (the app half is `docs/family_client.md`
> F5/F6).

## The stance — decided

The app's core started with one promise: **never lose a write, never lie
about a read**. Writes enter the journal first, always; reads the cache
can't answer fail honestly. That stance kept exactly what you had touched.

This document moves the stance one step: **the device is a replica**. Your
notes live here first and go home when they can — which is what the app's
own greeting says, so the code now agrees with it. dacru (the FUSE client)
crossed this line first, with the same `client` crate; the app core follows
its pattern. F5 made the replica **per family**: each key holds its own
journal, mirror, delete queue, media LRU and told-set under
`families/<hex root>/`, and "the box" below means whichever box of that
family answered.

What that means concretely, per verb:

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

## The mirror

On every `Online`, the core walks `views/notes`, refreshes every note whose
`modified` moved (`chunks/<id>` and `chunks/<id>/value`), drops the ids the
box no longer lists, and keeps an id index (`/talebox/ids`) so the next
cold start knows what it holds. This is dacru's `Syncer::resync`, ported.

Rules the walk keeps:

- **A pending write is never clobbered.** A whole value the journal still
  covers keeps the member's bytes; the box's version lands after the
  drain, through the ordinary ack → refresh path.
- **A queued patch is what the editor reopens on.** The walk asks the box
  for `chunks/<id>`, and a queued edit lives at `chunks/<id>/patch` — a
  resource the walk never touches, so one note is answered by two reads. A
  read of `chunks/<id>` therefore lays the queued patch's fields over the
  cached view's — title, body and parents — and **the base stays the
  node's**: `value_hash` names the version of record, and the patch has not
  landed. A hash of the patched text would name a version no note ever had,
  and every save made from that editor would be refused, or land as a
  phantom conflict copy. Folded, the editor opens on what was typed, and a
  save made from it is the patch's own fields against the same base — it
  coalesces onto the resource and loses nothing (`client/src/journal.rs`,
  `Log::push_at`). Both field clients fold where they answer a cached read:
  the app's core (`Shell::cached`, `app/src-tauri/src/core/mod.rs`) and the
  web (`view_with_patch`, `web/apps/chunk/store.js`). Creates have no such
  gap.
- **A pending create is never "dead".** An id the box's list doesn't know
  is only removed if the journal isn't carrying it.
- Notes are text; a household's worth is megabytes. The mirror has no cap.

## Creates — client-minted, journaled

`chunks.new` used to be a `PUT /chunk/chunks`, the one door that can't
queue. In the app it is now what an edit always was: a **field patch** —
`{title, body, parents}` — under an id the client mints (32-bit proquint,
same as `client::proto::mint_op`), sent to `chunks/<id>/patch` with no
`base`, which is exactly how the box knows a birth (`dbchunk::Patch::apply`;
`docs/notes.md`, "Writes are field-shaped"). The note is assembled where
the bytes are, never here. A taken id is re-minted by the core,
conflict-free. Both doors speak it: the browser takes the same write,
because the HTTP create is a whole value and the web does not assemble
notes.

Because the box's `views/notes` can't list a note it hasn't heard of, two
things cover the gap:

- the create **opens in the editor immediately** — on the fields it was
  made with, which is all a field client needs and all the queue holds
  (the patch is mirrored at queue time; the view replaces those fields
  when the box answers), and
- the core **overlays journal creates onto the cached `views/notes`**: a
  row synthesized from the queued patch's fields (`id`, `modified = now`,
  the body's ten-line preview), prepended, so the notes list shows the
  note the moment it exists.

Well and graph rows carry props/edges the core would have to fake, so they
don't get synthesized rows; the note appears there after the drain.

## Deletes — queued beside the journal, not in it

The journal cannot say "delete": an `Entry` is a signed value, and the
signing domain (`talebox-entry-v1`) is a protocol every stage, replay and
federation lane understands. Tombstones in the journal are the right
long-term answer *if* deletes should ever travel signed through stages —
that day, they inherit this queue. Until then:

- A `DELETE /chunk/chunks` the box can't hear lands in a **per-family delete
  queue** (`deletes.json`, beside the journal), answered `202 {queued}`.
- The ids vanish from the mirror immediately (cache entries removed, view
  rows filtered), and the queue counts into the honesty state like any
  other pending write.
- The queue drains when a box is back — whichever the plan dials — and
  **after** the journal is empty,
  so a queued create can't be deleted before it lands — over the same HTTP
  door the delete would have taken online. A 2xx confirms; a 4xx also
  confirms (the box saying "already gone" or "not yours" won't change its
  mind on retry); anything else stays queued.

Known limit, accepted: a delete is unconditional at the box, so a note
someone else edited after your offline delete still dies. Same property
the online delete always had — offline just widens the window.

## Search — the box's index, then ours

`POST /chunk/search` unreachable falls back to a case-insensitive substring
walk over the **fields** here — every mirrored row's `props.title` and its
`body`, plus the queued creates' patches. The whole values the mirror also
holds (base chains, and the raw editor's) are deliberately not walked: a
note's text is not a thing this side reads (`docs/notes.md`). Answers come
in the shape the search page eats (`id`, ten-line preview, `modified` when
the view is mirrored), marked `x-talebox-cached: 1`. The box's real index
(and its ranking) wins whenever it can be asked.

## kurji

Two different problems, two answers:

- **Bytes** (`GET /kurji/media/<id>…`): content-addressed and immutable per
  `(id, version)` — kurji dedups by blake3 — so viewed media goes into a
  capped disk LRU (256 MiB, entries ≤ 32 MiB, evicted oldest-first).
  Offline, the same GET answers from it. Range requests (video playback)
  are never cached: a window of a stream is not the file.
- **Views** (kurji's stream): these were deliberately uncached because
  resource names collide across services (`user`, `views/…` exist on both
  chunk and kurji) in one map. kurji now has its **own cache namespace**
  (`kurji_cache.json` per family), so its lists and stats answer last-known
  offline like chunk's do.

Uploads were already queued (the spool); unchanged.

## The honesty state is the machine's — built 2026-09-07

"Offline" is a standing state, not news — so it lives on the machine's hue
channel (`safety`: the serration, the berthed pip, home's ring), not in a
pill painted over the island, and so does a lost connection and a session
home refused. The old corner pill is gone (it used to sit exactly on the
editor's close button), and so is the launcher's line of words: the
tinted frame says *that*, and the one state that needs a person — signed
out — gets the one act, `Signed out — log in again` (in the app: `Signed
out — tap to sync`) bottom-left where the cards live, a sign-in that
brings you back to the same path.

Ratified (robustness 2026-09-06 §5-D6), so it stops being re-asked: a gear
is **always on screen**, whatever its size, and the machine is the **only**
status surface — in the plain browser too, where the socket is the truth
`honesty_status` does not mute (WEB-1, built: `web/common/utils/honesty.ts`,
fed by `Shell.svelte`; a socket refused before it opens asks `/auth/user`
once and a 401 ends the reconnect loop, WEB-4). No badges, no pills, no
per-island status. Words are the exception: the disappearing bottom-left
card (`Notifications.svelte`) for in-app sentences, OS app notifications for
the rare things that strictly need words (promise 16 keeps them few).
Canonical wording: `docs/ui/chrome.md` §"The gear is the status".

## What still needs a box

- Media bytes never seen from this device.
- Video seeking (ranges pass through).
- Share/access changes, settings (`auth` PATCHes) — honest failures.
- Conflict resolution keeps its own rules (the losing op folds into a
  named copy on every replica, never a machine merge — `replication.md`).

## Where it lives

| piece | file |
|---|---|
| the family's store, boot ladder and dial plan | `app/src-tauri/src/core/family.rs` |
| mirror, overlay, delete queue, per-stream caches | `app/src-tauri/src/core/mod.rs` |
| per-family leaf paths | `app/src-tauri/src/core/paths.rs` |
| delete interception, search fallback, media LRU hooks | `app/src-tauri/src/http.rs` |
| the LRU itself | `app/src-tauri/src/blob_cache.rs` |
| client-minted creates | `web/apps/chunk/store.js` |
| machine-state honesty | `web/apps/talebox/Shell.svelte` |
| cache iteration (search) | `client/src/cache.rs` |
