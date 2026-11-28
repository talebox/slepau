# Downloads, and who may see a record

**Status: postponed (2026-11-28).** Decided with the owner, studied in two
read-only passes, and deliberately not built. Nothing here is in the tree; when
it is opened, this file is the brief.

**Why one document.** Two campaigns were agreed in the same conversation and
they touch the same two facts about a record: *the bytes on my device* and *the
people who may read it on the box*. Written apart they would disagree about the
key a download is filed under (`/kurji/kurji/{id}`, the element's own key) and
about the one function that answers "may this person read this record"
(`may_read`). Written together they are one sentence per part, and the second
part names when the first part's cheap road gets deleted.

---

# Part I — the device's music

## 1. Three classes of cached bytes (decided)

The cache is one directory of URL-keyed entries
(`app/src-tauri/src/blob_cache.rs:31-45`). It becomes **three classes over that
one directory**, not three stores:

| class | limit | per item | evictable | counted |
|---|---|---|---|---|
| **general** — everything not music (pictures, posters, peaks, documents, notification images) | 256 MiB (`blob_cache.rs:20`, unchanged) | 32 MiB (`:23`, unchanged) | yes, oldest-first | its own total |
| **audio** — a record whose bytes are `audio/*` | 1 GiB | 100 MB | yes, oldest-first | its own total |
| **pinned** — an explicit download | none | none | **never** | **neither total** |

The owner's words, which are the whole of the policy: *"a pinned entry … should
download no matter what size … the cache on songs is different
accounting/opportunistic limits increased for rilti's items specifically …
downloads don't have limits (they're explicit user actions)."*

The three numbers that must not be confused: 1 GiB / 100 MB is the **audio
class's opportunistic budget**; a **pin has no ceiling at all**; and the
general cache keeps today's 256/32 exactly.

## 2. Where the class comes from: the bytes' own type

Every entry already stores its `content_type` (`blob_cache.rs:25-29`), written
from the node's own header by both writers (`http.rs:471-479`,
`media_origin.rs:459-464`). So the class is **derived at read**:
`class_of(content_type)` = `audio/*` → audio, else general.

- No `Meta` change, no migration: every entry already on a phone classifies
  correctly on its next read.
- The alternative — the caller declares its class at `put` — taxes four write
  sites (`http::fetch_bytes`, `media_origin::Tee`, `commands::download`,
  `notify.rs`) and every future one, and duplicates a fact the wire already
  gave us. The one act that is genuinely explicit — *pin this* — gets its own
  door (§5), which is where explicitness is worth paying for.
- Edge, accepted: a record whose probe carries no mime answers
  `application/octet-stream` (`media_origin.rs:459-464`) and lands in general,
  refused past 32 MiB — today's behaviour for that record, never worse.

The class splits the two per-entry ceilings as well, and both are enforced
twice: the write door (`blob_cache.rs:74`) and the streaming door that refuses
before it buffers (`media_origin.rs:451-455`). Pinned writes bypass both.

## 3. Pins: one label file, two authorities

`client/src/blobs.rs:41` already has a `pins` sidecar, and what transfers is its
**discipline, not its schema**: a file beside the bytes, read-modify-write,
tmp-then-rename, the directory as the truth, pinned keys never evicted
(`client/src/blobs.rs:377-441`, `:465-537`).

What does not transfer is the schema: there a pin is a 64-hex address with no
label, because a pin means *these bytes are kept*. Here a pin means *the bytes
for **this album** are kept*, and the album is not in the key.

So: **`pins.json` inside the media cache directory**,

```
{ "labels": { "album:<shelf key>": { "keys": [...], "at": <unix s> },
              "playlist:<owner/token>": { "keys": [...] } } }
```

- the pinned set is the **union of the keys**, computed on read — it cannot
  disagree with itself;
- a key is pinned iff some label names it, so there is no orphan-pin state;
  dropping a label *is* "remove this download" and the class LRU reclaims the
  bytes;
- inside the cache dir means per family for free
  (`core/family.rs:567` swaps the `BlobCache` on a family switch) and inside app
  data, so an uninstall or an Android "clear storage" takes bytes and labels
  together (`lib.rs:305-311`). A cleared cache is a device that never
  downloaded anything, and that is the whole recovery story.

**The join is split by fact, and that is the cheap answer.**

- **The core** is authoritative for *these keys' bytes are held and are not
  evictable*. It is handed a label string and a key list and stores them
  verbatim; it never learns what an album is.
- **The web** is authoritative for *this album's keys are these*. It already
  has that fold twice: `web/apps/rilti/browse.js` (`album_by_track`,
  `tracks_of`) and `web/apps/rilti/playlists.js` (`album_of`). An album's
  identity is the shelf's `key` (`slepau/rilti/src/shelf.rs:63-70`); a
  playlist's is `owner/token`.

"Is this album downloaded?" is therefore a comparison made on mount: the label
exists **and** every key the album names today is in it. Nothing else can
answer it, because only the shelf knows the ids and the shelf is derived on read
on the box. Putting that fold in Rust would be a third spelling of `shelf.rs`
for a device fact — refused.

The three missing-side states, all of them free because they are the same
comparison:

| state | what the surface draws |
|---|---|
| a label whose key's bytes are gone | *partly downloaded*; the press re-fetches only the missing keys and repairs the label |
| bytes with no label naming them | not a state: the pinned set is the union, so a dropped label frees them |
| the record deleted from the library | the shelf stops naming it; the label's bytes are **inert but immortal** until *Remove download* (the one real leak in this design, and the escape hatch is the same button) |
| the album re-imported under the same tags | *not downloaded* (honest: the held bytes are not the ones the shelf now names); a press writes a fresh key list and forgets the stale keys |

## 4. The key is the element's own key

Traced end to end: the shelf's `Track.id` (`shelf.rs:77-84`) → the queue's
`/kurji/kurji/{id}` (`web/common/stores/queue.js:70`) and the bar's own
`src` (`web/common/stores/bar.js:758`) → `media_url`'s loopback prefix
(`web/common/utils/origin.js:109`) → the origin strips it and rebuilds
`path?query` (`media_origin.rs:338-360`) → `media_key`
(`http.rs:519-541`).

**So a pin's key is `/kurji/kurji/{record id}`, bare** — no query, no origin, no
`?type=`. That is the same string the element asks with, so a download needs no
translation layer, and `only_a_whole_media_get_is_worth_remembering`
(`http.rs:1176-1196`) already pins the spelling.

- **Audio has no rungs.** A track plays at the bare record route and kurji
  serves the original, `immutable`, `is_final` (`ends.rs:325-345`, `:496-505`).
  One key per song, for ever.
- **A `Range` is not a rung.** A held entry is sliced for a ranged request
  (`media_origin.rs:250-295`), so a downloaded track scrubs offline with no new
  code — `with_nothing_answering_the_cache_plays_and_scrubs`
  (`media_origin.rs:887-912`) is already the proof.
- **The cover has a rung**, so a download pins it at the rung the surface draws
  (`web/common/utils/media.js:83`) or the sleeve is missing offline.

## 5. The download itself

**Slice one** uses `http::fetch_bytes` (`http.rs:411-479`): it resolves the box,
adds the core's cookie, and already stores a whole `200` (`:471-479`). A pin is
two lines around it. Headers: **none** — playback forwards `Range`/`Accept`
(`media_origin.rs:507-518`), a download wants the whole file and no `Range`
(`media_key` refuses one, `http.rs:529-531`).

**One rule from day one: never pin an answer that is not final.** A rung still
building is served as a stand-in with `no-store` + `x-upgrade-eta`
(`ends.rs:493-511`). Without the check, a fresh import's cover is pinned as a
small webp for ever (`web/common/stores/upgrade.js`'s header is the whole story
of that trap).

**Slice two** streams instead: `bytes_stream()` (already used,
`media_origin.rs:410-418`) into a `.part`, rename, commit outside the lock — the
`reserve`/`commit`/`abandon` shape of `client/src/blobs.rs:277-375`. That is what
lets the pinned path have no ceiling without holding the cache mutex across a
100 MB write.

**Progress** is cheap enough to take in slice two rather than defer the spinner's
honesty: `core::emit` (`core/mod.rs:1590-1603`) plus the bridge's generic
listener (`app/src/bridge.js:60-90`), one `talebox://pins` event per key done.
An album can be 300 MB on a slow link, and a button that says nothing for four
minutes gets pressed twice.

## 6. The button

**Correction to the conversation, kept because it decides the surface:** kurji
has no music album — `web/apps/kurji/Albums.svelte` is a *picture* gallery
(`web/apps/kurji/albums.js:12-20`, `:46-60`). The music surfaces are both in
rilti:

| surface | where | the verbs row |
|---|---|---|
| an album, opened | `web/apps/rilti/Tracks.svelte:76-94` | `▶ Play` (`:81-84`), `＋ Add to a list` (`:85-92`) — a third pill's neighbours |
| a playlist, opened | `web/apps/rilti/ListPage.svelte:132-160` | `▶ Play` (`:136-146`), `＋ Add tracks` (`:147-150`), `⋯` (`:151-159`) |

The album page is the cheapest first press: one album in hand, with its `key`,
`tracks[].id` and `cover` already resolved. The playlist page needs
`album_of(list, rows)` and a decision about an id the library no longer names —
`ListPage.svelte:166-173` already draws those rows as gone, so "skip it, count it
in `missing`" is free.

If the owner meant kurji's picture albums, that is a one-line third pill beside
`Albums.svelte:143-146` — and it is a *different* question (it pins stills), to be
asked on its own.

**State**: no global store. A pure module beside the pages,
`web/apps/rilti/pins.js` (`keys_of_album`, `keys_of_list`, `state_of` →
`none|downloading|partial|done`), a mount read from the core, and the press's own
promise. The nearest precedent is `web/common/stores/upgrade.js`: a module-level
map, no session, no socket. In a browser there is no core, so the button is
absent (`in_app`, `web/common/stores/bridge.ts:199`) — absent, not disabled.

**Marks**: `web/common/comps/marks.js` draws paths, never glyphs; there is no
download or kept mark today, so this slice adds two and one cell
(`web/apps/rilti/marks.test.js`'s `drawn()` already asserts path data and length).

## 7. The readout, and raising a limit

The directory is the truth, so the readout is one walk — the same walk `evict()`
does (`blob_cache.rs:102-129`), a few milliseconds for a family's cache, no
index, no counter:

```
cache_usage() -> { general: {used, cap}, audio: {used, cap},
                   pinned: {used, keys, labels} }
```

`used` per class excludes pinned entries, and `pinned.used` is what "not counted
against either" means in bytes. `cap` must come from the same place the evictor
reads, or the number and the behaviour disagree.

**Where it is drawn**: `web/apps/auth/Account.svelte`'s device grid (`:596-600`),
beside Background sound (`:640-662`) and Screen (`:671-…`): a fourth
`section.strip`, `in_app`-gated, "this device only". Not the account's allowance
row (`:418-440`) — that is the household's budget, not this device's disk; only
its *shape* (a sentence above, a folded receipt below) is worth copying.

**Where a raised number lives**: not `config/names.toml` — that is the box's
plumbing, read at boot and audited by `slepau/talebox/tests/it/config_audit.rs`.
The precedent is `app/src-tauri/src/core/vidni.rs:153-193`: a `Leaf` in
`device.json` beside `device.key`, read once at `Shell::open`
(`core/mod.rs:371`), written tmp-then-rename, one command
(`commands::device_word`, `commands.rs:847-856`). So `core/limits.rs` +
`limits.json` beside `device.json`, absent fields meaning the consts, and
`cache_limits(Option<Limits>) -> Limits` as get/set. A lowered cap must evict
immediately.

Two honest notes: the directory is **per family**, so a device-wide number means
"1 GiB each" when a device has two families (say it on the card, or make the
number per family — cheaper to say it); and **"see" cannot ship before the audio
class exists**, because on today's code a 40 MB FLAC is not cached at all
(`media_origin.rs:451-455`), so an audio readout would read zero and lie.

## 8. What cannot be built as stated

Both are in the **serving**, not the accounting, and both are known rather than
discovered:

1. **A held entry is read whole into memory for a ranged request**
   (`blob_cache.rs:49-64` → `media_origin.rs:250-295`), and `put` writes while
   holding the mutex (`core/mod.rs:791`). Tolerable at 32 MiB; a 100 MB pin
   stalls the origin across the read and across the write. The fix is slicing
   from `path()` (`blob_cache.rs:66`) and a `.part` write outside the lock —
   slice 5, not slice 1.
2. **The origin is node-first** (`media_origin.rs:338-379`). A downloaded album
   plays with *no box*; it does not play when a box answers `404` for a record
   it no longer holds. That is correct (the shelf is the truth about what
   exists), but "downloaded" will be heard as "plays no matter what" unless it
   is said out loud.

Also true and accepted: the audio class's **streaming** ceiling stays at 32 MiB
until `Tee` spills to a `.part` (`media_origin.rs:430`, `:474-483` buffers the
whole body), so a 100 MB song is downloaded, not opportunistically streamed,
until slice 5.

## 9. The slices

| slice | what it buys | cost | cells |
|---|---|---|---|
| **S1** class split + audio ceilings (`blob_cache.rs`, `media_origin.rs:439-473`) | a 60 MB FLAC is cached at all, for the first time | ~6–10 h | a song past the general ceiling is kept when it is audio; …when it streams; the three existing `blob_cache` cells unchanged (the regression net) |
| **S2** `pins.json`, the download command, the album's button | the whole design on one surface: press, bytes land, never evicted, plays with no box, *Remove* reclaims | ~12–18 h | a pinned entry survives a full class and counts against neither; a pin whose bytes are gone reads partial; `put_on_a_pinned_key_keeps_it_pinned`; `state_of` × four; `test app` — download, kill the box, play |
| **S3** the playlist's button | the second surface, and the "album changed under the label" story | ~3–5 h | `keys_of_list` with a gone id; partial |
| **S4** `cache_usage()` + `limits.json` + the Downloads card | the owner's third question, both halves | ~6–9 h (see ~3, raise ~3–6) | usage after a known set of puts; a lowered cap evicts now; a junk `limits.json` falls back to the consts |
| **S5** hardening | `Tee` spills to `.part`, `cached()` slices from `path`, free space before a download | ~1–2 d | the streaming ceiling cells; the pinned entry in `with_nothing_answering_the_cache_plays_and_scrubs` |

## 10. The paragraphs that become false

| doc | line | becomes |
|---|---|---|
| `docs/offline.md` | `:141` | three classes: general 256 MiB/32 MiB, audio 1 GiB/100 MB, pinned unlimited/never evicted/outside both sums |
| `docs/offline.md` | `:148-152` | "which the app does not have yet" — it does |
| `docs/offline.md` | `:238-240` | "past 32 MiB" → past *its class's* ceiling, and any album not downloaded |
| `docs/rilti.md` | `:383-396` | the critique's numbers are fixed by class and its **prescription is refused**: no second store, one key space, a label file |
| `docs/rilti.md` | `:600-606` | the key is the record route, not `/kurji/blob/{hash}`; the promised proof (*a pinned album is not evicted by a full LRU*) is S2's cell, finally written |
| `docs/rilti.md` | `:617` | open question 3 is **answered**: downloads are unlimited; the replacement honesty is the readout (§7) and the refusal sentence |
| `docs/family_client.md` | `:25` | one more file: `pins.json` |

---

# Part II — who may see a record

## 11. Today: four facts that never meet

1. **The read gate is one line and it is not per record.** `may_read` is
   `user != "public" || db.public_readable(id)` (`slepau/kurji/src/ends.rs:895`),
   with its own doctrine above it: *"one household … the record door has never had
   a per-record owner check for a person."* Applied to the bytes (`ends.rs:196`),
   the facts door (`:2335`), peaks (`:2149-2154`) and versions (`:302-305`).
2. **The public flag is the only per-record audience.** `Media::shared`
   (`db/mod.rs:123-131`) → `public_readable` (`db/def.rs:2421-2429`), settable
   only on the counter (`db/def.rs:1233-1241` — *"a crawl lands a whole home
   directory and none of it should be one PATCH from the open web"*), plus a
   public-claim grant from a shared note (`ends.rs:1189`). A logged-out reader is
   `public`; the record's URL *is* the share link, and the refusal already says
   so: *"No public share for this file. Ask its owner for a link, or log in."*
   (`ends.rs:196-205`).
3. **The per-member ACL that works is on notes.** `DBChunk::has_access`
   (`slepau/chunk/src/db/dbchunk.rs:203-220`, `447-473`: owner ∪ the `access`
   prop) is enforced on the socket's list/one/guest-tier reads
   (`db/graph.rs:521-533`, `:572-582`, `:548-571`) and on writes
   (`socket.rs:1420`). **A media record has no equivalent**, and tavla's
   attachment module says whose business that is out loud:
   *"kurji's access rules — not this module — decide what they may read"*
   (`slepau/tavla/src/attachments.rs:175`).
4. **Listings are fenced to the asker's own ids**, in exactly three places
   (`db/views.rs:2623`, `:2661`, `:2739`), while views themselves are owner-keyed
   data (`db/views.rs:2413`, `:2422`).

The result: *can I read this record* and *does my shelf list it* are different
questions with different answers, and neither knows about a conversation.

## 12. What the household question exposed

A picture attached to a **private conversation** is a kurji record with the
household's read gate: every member who learns its id can read it, and the id is
in the note's body. That is not a bug in tavla or in chunk — it is the absence of
a kurji-side answer — and it is the reason this part is not just "let my wife see
my albums".

## 13. The security line, in three parts

1. **The interim scope must refuse `public`.** kurji authenticates every request
   but never *requires* a login to read (`serve.rs:183` authenticates; the read
   routes carry no `auth_required`), so an anonymous caller is `public`, and a
   blank view ask mints a `public`-owned home view (`db/views.rs:2309`). A
   household scope with no gate would hand a logged-out visitor **every id on
   the box**. The gate is one line and it is the diff's only security line, so
   it is a cell, not a comment.
2. **The sockets' gates are hand-spelled, one per case.** `stage` refuses
   `public` with *"A stage is family state; this socket is nobody's"*
   (`slepau/chunk/src/socket.rs:699-700`), `pose` the same (`:741-742`), the
   sealed counter separately (`:826`), and the box's sentence about who may
   write what is *"a client rule, not this box's"* (`db/cue.rs:970-974`). Three
   `public` refusals written by hand is a shape, not a rule; it is the same
   question the record ACL asks, and it should be answered once.
3. **The room itself is right and stays right**: a cast names a record id, and
   what decides whether it plays is the *screen's own* session, not the caster's
   (`app/src-tauri/src/http.rs:163-164`; the core holds one token). Y's record on
   X's screen is not a refusal case today, and must not become one by accident
   when the ACL lands.

## 14. The interim: a request-scoped household view (scaffolding)

The cheap road to "her shelf shows his albums", studied and costed
(audit, 2026-11-28): a **scope word on the view page request**, not a stored
flag and not a new resource.

- `views/{id}/paged` gains an optional `household` on `CursorQuery`
  (`slepau/kurji/src/db/view.rs`), `serde(default)`, skipped when false so every
  existing echo is byte-identical;
- `db/views.rs`: `scope_ids(owner, scope)` — `Mine` is today's
  `owner_ids(owner)`; `Household` is the union the index already holds — and
  `scope_records`; `membership_of` (`:2623`, `:2661`) and `folder_members`
  (`:2739`) take the set; `resolve_membership`/`resolve_view` thread the word;
- `slepau/kurji/src/socket.rs`: the `views/{id}/paged` branch (`:852-867`) passes
  it, refuses it to `public`, and `CachedView`/`ViewPages` (`:126-157`, `:213`)
  must match on the scope — one socket serves every store on the page, so her
  room's grid and her shelf would otherwise share one resolution;
- `web/apps/rilti/shelf.js:57`: one word in the query object.

**Cost: ~1 day.** The threading is mechanical; the socket cache and the gate are
the work. Six other call sites keep passing `Mine`, and `db/parity.rs` is the
proof that nothing moved.

**It is scaffolding, and must be labelled as such when it lands**: it has no
per-record selectivity, it is all-or-nothing, and it is a request field any
member may set on any of their own views. **§15 replaces it**, and on that day
the scope word is deleted rather than kept beside the ACL.

Three things it explicitly does **not** widen: `places` (path disclosure is a
different question; `db/views.rs:2938`, `:2948`), search's id sieve
(`socket.rs:3366`), and any second listing resource — `views/all` is a killed
road pinned by three cells (`socket.rs:1172-1186`,
`the_counter_only_listing_road_is_refused`).

## 15. The proper build: one audience for a record

**Intent.** One function answers *who may read this record*, and every existing
mechanism becomes one of its inputs instead of a separate path:

```
audience(record) = { public?            // Media::shared + the counter rule
                     household?         // today's behaviour, made explicit
                     members: [...]     // chunk's note ACL shape, per person
                     collections: [...] // the new one: a named list of ids
                   }
may_read(id, user) = audience(id).admits(user)
```

Four inputs, each already real somewhere in the tree:

| input | where it exists today | what it needs |
|---|---|---|
| **the record's own public flag / link** | `Media::shared`, `public_readable`, the counter rule | nothing: it becomes the `public` input and keeps its door |
| **a shared note's per-member ACL** — and therefore **tavla's pictures** | `DBChunk::has_access` (`dbchunk.rs:203-220`), the note's `access` prop | the *link* from a record to the notes that embed it — the record knows no note today |
| **the household** | `may_read`'s `true` for any member | it stops being a constant and becomes a stated input (`Household`), so it can be narrowed later without a rewrite |
| **a shared collection of records** — "these albums, for her" | nothing | a new side index beside `owner_ids` (`db/def.rs:3867`): `audience_of: HashMap<MediaId, Audience>`, additive, `serde(default)`, no rewrite of `Media` (which carries no owner at all, `db/mod.rs:118-121`) |

The shape that makes it slot in: **an audience is data on the record, and the
collection share is one more row of that data.** A note's ACL and a collection's
share are the same verb at different granularity, and tavla's pictures come for
free the moment the note's ACL is an input — because the note already knows who
may read it, and the attachment's record id is in the note's body.

**Then the listing follows the audience.** A view's universe becomes "the ids
whose audience admits me", not "the ids I own" — which is what makes her rilti
shelf list his albums *through the same mechanism* that stops her reading his
private pictures. One sentence, two features.

## 16. What must not change

- **A guest sees only `public_readable`.** Every widening is a gate that refuses
  `public`, and every widening gets that cell.
- **The tree's provenance rules** (`slepau/kurji/src/attic.rs:206-243`) and
  `places`' asker-scoping: *where a thing is* is a different question from *may I
  read it*, and the ACL does not answer it.
- **Views stay owner-keyed as data.** The audience changes a view's *universe*,
  not its row's owner; `get_view` still refuses another member's view.
- **The room's behaviour**: a screen plays what its own session may read.
- **The write doors** stay owner-only (`is_owner`, `db/def.rs:1741`): she may play
  his albums, not rename or delete them.

## 17. The socket's line, fixed once

The same `audience` function, asked at the door, replaces the three hand-spelled
`public` refusals (`socket.rs:699`, `:741`, `:826`) and gives the view scope its
gate by construction. The rule, stated once and in one place: **a socket read is
served to a session; what it may see is `audience`'s answer, and a resource that
needs an account says so by needing one, not by checking a string.** The pose's
and the stage's existing sentence (*"family state; this socket is nobody's"*)
becomes the `Household` input's own word rather than a separate check.

## 18. Cost, order, and the cells that catch a leak

| step | what it buys | cost | the cell that catches a leak |
|---|---|---|---|
| **A1** the household scope (§14) | her shelf, now; scaffolding | ~1 d | a household page over two owners; `public` asking household is refused; the cache cell (scoped and unscoped are two pages) |
| **A2** `audience_of` + `may_read` from it, with `Household` as today's value | the function exists; nothing widens yet | ~2–3 d | `db/parity.rs` unchanged; every current read cell unchanged |
| **A3** the collection share (a list of ids + who) and its surface | "these albums, for her" | ~3–5 d | a shared collection lists for her, not for a guest; a record in it is readable by her, not by a guest |
| **A4** note→record links, so a picture inherits its conversation's ACL | tavla's pictures stop leaking to the household | ~2–3 d | a record embedded in a private note is unreadable by a third member; the note's own cells unchanged |
| **A5** the socket's line (§17), scope word deleted | one gate, one sentence | ~1–2 d | the three `public` refusals replaced by one, with the same answers |

A2 before A3 is deliberate: with `Household` as today's value, the *shape* lands
before anything widens, and `db/parity.rs` proves it.

---

# Part III — the order when it is opened

1. **S1** (the audio class) — the only slice that pays off on its own, and the
   prerequisite of every number the owner wants to see.
2. **S2** (pins + the album's button) — the owner's design, one surface.
3. **S3**, then **S4** (see, then raise).
4. **A1** only if the shelf is wanted before the ACL — and it is deleted by A2/A5.
5. **A2 → A5** is the real project: one audience for a record, four inputs, one
   gate. **A3** (collections) is what makes "shared with her, visible in rilti"
   a permission rather than a widening.

Nothing in Part II is needed for anything in Part I: a device's download is a
device fact that replicates to nobody. That is why Part I can land first without
pre-judging the ACL.

---

## Open questions for the owner — the answer I take if he says nothing

1. **The audio class's numbers**: 1 GiB total, 100 MB per item, pins unlimited.
   *Silence:* exactly that (he has said it once).
2. **The pin identity join.** *Silence:* the split of §3 — the core holds
   `label → [keys]`, the web re-derives an album's keys on mount.
3. **See and raise**: one change after the class exists. *Silence:* S4 as one
   slice with two rows.
4. **The household scope**: land the scaffolding now for her shelf, or wait for
   the ACL. *Silence:* wait — Part II's A2 is the cheap half of the same work and
   A1 is a road that gets deleted.
5. **Collections' shape**: a list of record ids shared with named members, or
   "album/playlist shared with the household". *Silence:* named members, because
   `share: nina w` already reads that way on notes and the household is one of
   the names.
6. **Whether a downloaded album may be served to another device** on the same
   account. *Silence:* no — a download is this device's fact (`docs/rilti.md`
   §4's opening sentence).

## What this document does not decide

- tavla's own sharing UI, or whether a picture's audience is ever shown in the
  conversation.
- Whether an "album" becomes a stored row (today it is a fold of tags,
  `slepau/rilti/src/shelf.rs:1-10`, `:151` — and two members' copies of one album
  fold into one album with duplicate titles the moment listings widen; that is
  inherent, not a defect to fix here).
- Groups. A family is a set of boxes under one root key (`docs/family.md:21-23`);
  there is no group table anywhere, and none is proposed.
- Video bytes: the class rule is `audio/*`, so a film stays general and stays
  uncacheable past 32 MiB — unchanged, deliberately.
- The browser's Cache API / IndexedDB / a service worker: the cache is the
  core's, and the browser lane has no core.

## Provenance

Two read-only studies on 2026-11-28, both at `7b857e9c`, are the source of every
line number here: the cache/pins study (`blob_cache.rs`, `media_origin.rs`,
`http.rs`, the rilti surfaces, the account page) and the listing study
(`db/views.rs`, `ends.rs`, `socket.rs`, `shelf.rs`). Where they disagreed with an
earlier audit, this file follows the code: the shared tree is **kurji's**
(`slepau/kurji/src/attic.rs`), not chunk's, and it cannot serve a shelf — its rows
carry no probe, so `shelf.rs:137-139` would render empty; and kurji's
`Albums.svelte` is a picture gallery, not a music album.
