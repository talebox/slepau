# The note — its shape, its identity, and the two devices

> **Status: built, 2026-09-16; swept 2026-09-26 at `c79826f0`** — the
> foundation, `chunk`, `dacru`, the `client`, the app and the web all
> speak v2, the grammar lives in one crate
> (`notci`) that every Rust consumer links, and the tales' own copies under
> `docs/tales/` moved to the block, pinned by
> `slepau/talebox/tests/it/tales.rs`. `agent test`, the web suite and
> `app check` are green — the one dacru failure this line carried
> (`world::tests::the_incremental_rebuild_lands_where_the_full_one_does`)
> was the incremental rebuild leaving a listing built against a grace
> name that moved in the same rebuild; fixed 2026-09-23.
> Supersedes the line-1 grammar in `docs/dacru.md` §The chunk room (title,
> props and parents all move; the mount contract and the syscall table are
> rewritten there to match). Nothing is deployed with real data, so there is
> **no migration**: v2 is the format.

## The format (v2)

```
# The spine 🦴

> 🚪 Side room.

The power went at 2 a.m. — something on the desk had been humming…

id: tikat_furim
parents: nivid_barop
conflict_of: tikat_furim
album: v1
share: public read
```

- **Line 1 is the title**, `# ` + one non-empty line, nothing else ever:
  `standardize(title)` is the mount's filename (`ref`), and no parsed title,
  no note. `->`, `=` and brackets are ordinary prose in it.
- **The props block is the tail**: the trailing run of `key: value` lines,
  counting **only if the line above is blank** — scan back over
  `^([a-z0-9_]+): (.*)$` lines, then require the blank. No blank, no block:
  a body ending in `deadline: friday` keeps those lines as prose.
- **Reserved keys** — `id`, `parents`, `conflict_of`, `share`/`access`;
  everything else in the block is an ordinary prop. Derived fields (`title`,
  `ref`) are computed from line 1 and are **never** shadowed by text.
- **`parents: a, b`** — comma-separated proquints in text order, the same
  split the arrow used. A note is parentless until one says otherwise.
- **`id:` is the note's own id** — every stored note names itself.
- Canonical bytes: `# Title\n\n<body>\n\n<block lines>\n`, one blank line
  before the block, one trailing newline. A note with no props ends at its
  body. Splices preserve every byte they do not own; `build` emits canonical.
- **No version marker.** The growth rule is `docs/doc_format.toml`'s, kept
  for the day there is real data: a field added with a default sense does not
  raise a format; changing what a field means does, and a newer format is
  refused by name.

## Identity — a claim, believed once, enforced always

`id:` is the note's identity in its own bytes; the invariant is total:

- **Every stored note's text names its own id.** A write whose value has no
  claim, or a claim that disagrees with the record id, is **refused** by the
  server (chunk) — loud, at the door, on every write; extraction is already
  on every op, so the check is free.
- **A claim is believed only at birth, by the door.** A file arriving with
  `id: X`: free → the note is born as `X`; taken and byte-identical → nothing
  happens; taken and different → the ordinary conflict copy, never a silent
  overwrite and never an alias. The door's comparison ignores the parent edge
  the destination directory implies (`add_parent` is idempotent, so the same
  parent is not a diff).
- **The door is forgiving locally, the server is strict.** dacru rewrites a
  missing claim before sending (a desktop user who deletes the line gets it
  back) and **refuses** a save that claims a *different* id — an alias
  attempt, failing at save, not at sync.
- **A re-mint rewrites the text in the same breath.** `remint_resource`
  (`client/src/proto.rs`) moves the path only; its callers
  (`conn/session.rs` on `IdTaken`, `demote.rs` on a Fresh conflict) and
  `dacru/src/world.rs::remap` must carry the new `id:` in that same entry.
- **A conflict copy names itself and its origin.** `conflict_value`
  (`slepau/chunk/src/db/conflict.rs`) builds `# Title (op)`,
  `conflict_of: <original>` and the copy's own derived id.

`id:` is not a name and cannot be typed into existence: only a birth adopts
one, and only for an id whose owner said so. `.by-id/` stays a read door.

## One grammar, Rust once, and nothing in JS

The grammar lives once, in `config/regex.toml`, baked by each crate that
needs it and inlined into the web by Parcel. The *region logic* — walking the
tail, splicing a line, rebuilding the block — lives once too, in **`notci`**,
a small pure-Rust crate (no axum: the Android build and the mount link it)
owning `extract`, `build`, the splices, `standardize` and the claim's
`set_claim`. `common` re-exports it (`common::note`,
`common::utils::standardize`), `dacru` and `client` link it directly: one
implementation, three consumers, `config/note_vectors.json` asserting it.

**The web and the app never parse a note's text.** They are field clients —
they read the fields a view carries, they write fields, and the text is
assembled where the bytes are. Four things make that true:

- **Views carry the fields.** `ChunkView` carries `props.title` and
  `props.parents` (the parent ids) and grows **`body`** — the note minus
  title line and block, the last body line's terminator included — and
  `value_short` becomes a *body* excerpt, so a card, a search row and a
  notification render without the block. A field editor takes one newline
  off that terminator (`pages/fields.js`'s `fields_of`); `build`/`set_body`
  write it back, so a save of the stripped body changes no byte of the value.
- **Writes are field-shaped.** The resource table grows one row under
  `chunks/{id}/`: a patch (`title?`, `body?`, `parents?`, `access?`, `base`)
  the server assembles into a value with the note's own block kept intact —
  `id:`, `conflict_of:`, shares and unknown props preserved. A field op
  queues like any other op, and the assembly happens where the value lives.
- **The conflict page's "keep this copy" is a patch too** — not a JS line-1
  splice (`web/apps/chunk/pages/conflicts.js::keep_value`).
- **The mount remains the only whole-value writer**: it holds the text and
  splices the block, and it is the one place a human sees the metadata:
  *the mount speaks bytes, the views speak fields.*

The corpus, `config/note_vectors.json`, pins that implementation: curated
cases (blocks, prop-shaped prose with and without the blank line,
multi-parent, empty bodies, emoji/CJK titles, CRLF, missing trailing
newline), **operation vectors** (`{value, op, args, expect}`, in bytes) and
round-trip properties (`extract(build(n)) == n`, `build` idempotent on
canonical values); `notci`'s own tests assert it.

## The primitive

The v2 splice has three constraints that are not negotiable:

1. **Never re-emit the block from the props map.** Props are a
   `HashMap<String, Value>`; iteration order would differ between replicas,
   and these bytes feed `fnv1a` bases, `Edit.value_hash` and `conflict_id`.
   Edit the block as text, in place, in canonical key order.
2. **Never reflow the body.** `line1_edits_keep_the_body_byte_for_byte` is
   what lets the mount splice into a held FUSE buffer and keep the base
   chain; it stays true for the block.
3. **Every writer produces the same bytes.** The live path, the relay,
   `DBData::apply` and `fold_chunks` must derive identical text for a copy's
   value, or one conflict forks into two ids.

## What is new for me — the member's mark

**"Is there anything new?" is a member's question, not a device's.** It used
to be answered out of each device's own cache: a phone and a laptop on one
login were told the same thing twice, and a device that lost its cache was
shown the whole house. The place moves to the box, beside the notes, where
every device that shares a login reads the same one (`slepau/chunk/src/db/mark.rs`
owns the whole service side).

Two HTTP doors, and no more:

- **`POST /chunk/mark {place}`** — "this member has read chunk up to
  `place`", written by the member, for the member
  (`slepau/chunk/src/db/mark.rs::DB::mark`). Idempotent and monotone: a place
  at or before the one held is a no-op (`moved: false`) that writes no fact,
  and a rewind never moves it. Answers `{place, moved}`.
- **`GET /chunk/since → {place, ids}`** — the place the box now stands at and
  the notes that moved past the member's mark, newest first
  (`slepau/chunk/src/db/mark.rs::DB::since`). A member who has never marked is
  told everything; a member with nothing new is told `{place, ids: []}`.

…and one socket read, `views/mark → {place}` — the member's own place, live
(`slepau/chunk/src/socket.rs`, `Chunk::ViewMark`). It is the same truth
`since` answers, pushed so a client can fold it against the `modified` stamps
it already holds instead of fetching the listing a second time. A move pings
the member's own devices and nobody else's (`ends.rs::mark_post`), exactly as
tavla's `/seen` does, so the other device clears without a cache.

**It is a filter over the listing, not a walk of the log.** `views/notes` →
`db/view.rs` → `db/graph.rs::Graph::get_chunks` already answers the member's
readable set; `since` filters that, so a note the member may not read is
never named and never moves `place`. The op-log was the tempting shortcut and
it is the wrong one: a delete lives there and it is not permission-filtered,
so a `since` built on it would name notes a member may not read.

**The place is `modified`, and that is a compromise.** The only per-note stamp
chunk keeps is `modified` (`db/chunk.rs::Chunk`) — `common::utils::get_secs()`,
a wall clock at second resolution, stamped by the box that applied the write.
The fact layer's principle is that no wall clock decides, and this one does;
it is used because nothing cheaper exists (`slepau/chunk/src/db/mark.rs`'s
comment owns the argument, and no new per-note index was minted for this
slice). Two consequences are pinned rather than papered over:

- **The place is an exclusive upper bound**: a note stamped in the very
  second the mark names is one the member has been shown, so `since` does not
  name it — every reader compares strictly past (`modified > place`), the box
  (`db/mark.rs::DB::since`) and the client alike. The price is the mirror of
  the inclusive reading: a note stamped in that same second and landing
  *after* the mark was taken is not named. The inclusive reading is the worse
  failure — it never converges, bolding the newest note's gear for ever, and a
  permanently bold gear is no gear at all.
- **A clock behind a mark is invisible**: a note written on a box whose clock
  trails the member's place will never look new. This read cannot fix it and
  does not pretend to.

**A deletion is not here.** `Op::ChunkDel` is a real fact, but no listing
exposes a deleted note — it is simply absent from `views/notes`, and so from
`since`. This read cannot report a deletion, and the client's own id-diff
stays the only delete detector.

**What it costs.** A mark is a fact (`slepau/chunk/src/db/spine.rs::Op::Mark`),
one log entry per move, durable and carried in a backup like the rest of
chunk's log; a no-op writes none. The no-op check reads the live `Marks`
(`db/mark.rs::Marks::raise`) — already in memory — so it costs a lookup, not
the whole-log fold `tavla`'s `mark_seen` pays on every call. `since` is one
pass over the caller's own listing. The mark is the member's alone: it comes
off the caller's own claims, and no other view reads it.

### The client half

**A mark is what the member saw.** The web writes it (`web/apps/chunk/read.js`)
only while a page that draws notes is mounted — the flat listing, the well,
and the editor with a note open (`web/apps/chunk/pages/Notes.svelte`,
`pages/Well.svelte`, `pages/Edit.svelte`) — **and the window is visible and
focused** (`in_front`, the browser half of the app's `notify::in_front`),
debounced about a second, and flushed on the way out — the same stance tavla's
`apps/tavla/lib/read.js` takes, word for word: *a read you did not do is worse
than a dot you did not clear*. The place named is `read_place`: the newest
`modified` among the notes **actually drawn** (the listing's slice, the well's
one level of children, the note open in front), never the box's newest and
never a second invented to round past it — writing ahead of what was shown
would hide a note by claiming to have read it.

**One reading, two surfaces.** Home's gear and chunk's own page both take
chunk's news from `apps/chunk/store.js::unread$`: `views/mark` folded against
`views/notes` by `@utils/news::any_unread`, the one seam the shell hands to
home's hero and the machine's corner gear alike (`Shell.svelte`'s `says`). So
the two cannot disagree, and reading the notes anywhere clears the gear
everywhere — cross-device, out of the box's own mark, never a local cache. A
never-answered mark is nothing to say; `{place: null}` is a member who has
never marked, and every note is new to them.

The client compares **past** the place, not at-or-after it: a note stamped in
the mark's own second is one the member was already shown, and tavla's own
`unread` keeps the same rule (strictly after the watermark's node). The box's
own `GET /chunk/since` keeps it too (`slepau/chunk/src/db/mark.rs::DB::since`
compares strictly past): one number, one meaning, so the box and the gear give
the same answer for the same note at the same second. The price is the mirror
of the pinned hole — a note stamped in the mark's own second, landing *after*
the mark was taken, does not bold the gear — and it is read the same way a
clock behind the mark is: pinned, not papered over.

**The write road, and the app.** The mark is a `POST /chunk/mark {place}`,
`quiet` so a read never ticks the gear. A browser reaches it directly; the app
reaches it the way it already reaches `/tavla/seen` — the web UI's own
`fetchJson` (`web/common/utils/network.ts`) falls through to the bridge's
`fetch` (`app/src/bridge.js`), which carries the request over Tauri IPC to the
core (`app/src-tauri/src/http.rs::forward`), cookie and all. No app-side code
is needed for chunk's mark: it is the one road the app's `/seen` already takes.

## The touch editor

The raw textarea is **the mount's editor** — the block is text and the file
is the interface — and in an island it is a **device setting**, in chunk's
drawer (`web/apps/chunk/comps/Drawer.svelte`) and offered on every screen,
the phone included (owner's ruling, 2026-09-25): `Edit.svelte`'s `raw` is
the setting alone, no width turns it off. What every screen opens unless you
ask for the textarea is the field editor: a title input, one chip row, and a
body that takes emoji and media like the raw door always could.

That is honest because **the body is the note's body**: `(image/<id>)`,
`(video/<id>)` and `/kurji/<id>` are body text, and the server splices the
fields into the note that is there — the same words land exactly where the
raw textarea would have put them.

The chip row is **one row for two kinds of fact** — a parent and a reader —
because both are a name at a thing, each a tap. A share chip is the parent
chip's shape, same `×` and all: it names the person and their level
(`r`/`w`/`a`), and the level is a real button — a tap cycles it. `+ parent`
and `+ share` open the same floating picker; the share one offers the
household's members first (`GET /auth/fed`'s people, asked on the tap that
opens it — auth's own roster, nothing new stored), then the users the notes
already name, the owners they carry and `public` (the one name a note answers
to at `/page/<id>`, the rail's "Copy Static Page Link"), plus whatever is
typed. A roster that cannot be fetched — a signed-out device, no auth,
offline, chunk's own guest door with nobody home — leaves the rows' names as
the floor, and the picker says nothing extra; the menu scrolls, so a household
of twenty is offered whole. Only the note's owner, or someone an `Admin`
share names, gets the editable row; everyone else sees the shares as words
and a sentence saying who may change them. The fence itself is
`DBChunk::try_clone_to`'s — the screen does not offer a write the box would
refuse, and a refusal the box still makes is shown as the box's own word.

Nothing the field editor hides can be lost on save: it sends its fields
(title, body, parents, access) and the base, and the server splices them into
the note that is there — the claim, `conflict_of:`, the props nobody edited
and every block line it didn't name all stay. `access` rides every save like
the rest, collapsed to one entry per user; an unchanged set is written back
as the same `share:` line, so naming it always costs no bytes. Candidate
parents come from `views/notes` (cached, offline-safe), then search while
typing, then the graph for "around me"; offline, a field edit queues like any
other op.

A diff stays raw on purpose — it is a repair tool and should show the whole
truth, block included.
